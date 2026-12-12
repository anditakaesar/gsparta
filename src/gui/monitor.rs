use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::error::Error;
use crate::gui::matcher::{PhysicalButtons, match_pressed_buttons, match_status_transition};
use crate::gui::reader::ReadError;
use crate::hidraw::{G300sHidraw, KeyboardReport};
use crate::protocol::{DeviceStatus, ModeConfig};

const POLL_TIMEOUT_MS: i32 = 120;
const STATUS_POLL_INTERVAL: Duration = Duration::from_millis(120);
const RECONNECT_DELAY: Duration = Duration::from_millis(600);
const STOP_SLEEP_STEP: Duration = Duration::from_millis(50);

/// Asynchronous updates pushed from the background `hidraw` monitor to the GUI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonitorEvent {
    /// Connected (or reconnected) and loaded all 3 hardware profiles + live status.
    Synced {
        status: DeviceStatus,
        configs: [ModeConfig; 3],
        has_mouse_stream: bool,
    },
    /// Active hardware profile mode or active DPI slot changed.
    StatusChanged {
        status: DeviceStatus,
        /// Physical buttons inferred as the trigger (e.g. `ModeSwitch` / `DPICycle`).
        pulsed: PhysicalButtons,
    },
    /// Physically held or briefly clicked button masks updated.
    ButtonsChanged {
        held: PhysicalButtons,
        pulsed: PhysicalButtons,
    },
    /// Device disconnected, busy, or unreadable; monitor will keep retrying automatically.
    Disconnected(ReadError),
}

/// Owning handle to the background `hidraw` monitor thread. Stops cleanly on [`Drop`].
pub struct LiveMonitor {
    rx: Receiver<MonitorEvent>,
    stop: Arc<AtomicBool>,
}

impl LiveMonitor {
    /// Spawn the background `hidraw` monitor thread.
    pub fn start(ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_worker = Arc::clone(&stop);

        thread::Builder::new()
            .name("gsparta-hidraw-monitor".to_owned())
            .spawn(move || run_monitor_loop(&tx, &stop_worker, &ctx))
            .expect("spawn hidraw monitor thread");

        Self { rx, stop }
    }

    /// Drain all pending events without blocking the UI thread.
    pub fn drain_events(&self) -> Vec<MonitorEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            events.push(ev);
        }
        events
    }
}

impl Drop for LiveMonitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

enum SessionExit {
    Stopped,
    Disconnected(Error),
}

fn send_event(tx: &Sender<MonitorEvent>, ctx: &egui::Context, event: MonitorEvent) -> bool {
    if tx.send(event).is_err() {
        return false;
    }
    ctx.request_repaint();
    true
}

fn notify_disconnect(
    tx: &Sender<MonitorEvent>,
    ctx: &egui::Context,
    last_error: &mut Option<ReadError>,
    err: &Error,
) -> bool {
    let read_err = ReadError::from_error(err);
    if last_error.as_ref() != Some(&read_err) {
        *last_error = Some(read_err.clone());
        return send_event(tx, ctx, MonitorEvent::Disconnected(read_err));
    }
    true
}

fn sleep_interruptible(stop: &AtomicBool, total: Duration) {
    let start = Instant::now();
    while !stop.load(Ordering::Relaxed) && start.elapsed() < total {
        let remaining = total.saturating_sub(start.elapsed());
        thread::sleep(remaining.min(STOP_SLEEP_STEP));
    }
}

fn run_monitor_loop(tx: &Sender<MonitorEvent>, stop: &AtomicBool, ctx: &egui::Context) {
    let mut last_error: Option<ReadError> = None;

    while !stop.load(Ordering::Relaxed) {
        let dev = match G300sHidraw::open() {
            Ok(dev) => dev,
            Err(err) => {
                if !notify_disconnect(tx, ctx, &mut last_error, &err) {
                    return;
                }
                sleep_interruptible(stop, RECONNECT_DELAY);
                continue;
            }
        };

        match run_connected_session(&dev, tx, stop, ctx, &mut last_error) {
            SessionExit::Stopped => return,
            SessionExit::Disconnected(err) => {
                if !notify_disconnect(tx, ctx, &mut last_error, &err) {
                    return;
                }
                sleep_interruptible(stop, RECONNECT_DELAY);
            }
        }
    }
}

fn run_connected_session(
    dev: &G300sHidraw,
    tx: &Sender<MonitorEvent>,
    stop: &AtomicBool,
    ctx: &egui::Context,
    last_error: &mut Option<ReadError>,
) -> SessionExit {
    let mut current_status = match dev.read_status() {
        Ok(status) => status,
        Err(err) => return SessionExit::Disconnected(err),
    };
    let configs = match dev.read_all_modes() {
        Ok(configs) => configs,
        Err(err) => return SessionExit::Disconnected(err),
    };

    *last_error = None;
    if !send_event(
        tx,
        ctx,
        MonitorEvent::Synced {
            status: current_status,
            configs: configs.clone(),
            has_mouse_stream: dev.has_mouse_stream(),
        },
    ) {
        return SessionExit::Stopped;
    }

    let mut mouse_buttons = 0u16;
    let mut keyboard = KeyboardReport::default();
    let mut last_held = PhysicalButtons::EMPTY;
    let mut last_status_poll = Instant::now();

    let disconnect_with_cleanup = |err: Error, held: PhysicalButtons| {
        if !held.is_empty() {
            let _ = tx.send(MonitorEvent::ButtonsChanged {
                held: PhysicalButtons::EMPTY,
                pulsed: PhysicalButtons::EMPTY,
            });
        }
        SessionExit::Disconnected(err)
    };

    while !stop.load(Ordering::Relaxed) {
        let batch = match dev.poll_input(POLL_TIMEOUT_MS) {
            Ok(batch) => batch,
            Err(err) => return disconnect_with_cleanup(err, last_held),
        };

        let active_cfg = &configs[current_status.mode as usize];

        let transient = if batch.mouse_buttons_seen != 0 || batch.keyboard_seen.is_some() {
            match_pressed_buttons(
                active_cfg,
                batch.mouse_buttons_seen,
                batch.keyboard_seen.unwrap_or(keyboard),
            )
        } else {
            PhysicalButtons::EMPTY
        };

        if let Some(m) = batch.mouse_buttons {
            mouse_buttons = m;
        }
        if let Some(kb) = batch.keyboard {
            keyboard = kb;
        }

        let held = match_pressed_buttons(active_cfg, mouse_buttons, keyboard);
        let newly_pressed = (held | transient).difference(last_held);

        if held != last_held || !newly_pressed.is_empty() {
            last_held = held;
            if !send_event(
                tx,
                ctx,
                MonitorEvent::ButtonsChanged {
                    held,
                    pulsed: newly_pressed,
                },
            ) {
                return SessionExit::Stopped;
            }
        }

        if batch.vendor_event || last_status_poll.elapsed() >= STATUS_POLL_INTERVAL {
            last_status_poll = Instant::now();
            match dev.read_status() {
                Ok(next_status) if next_status != current_status => {
                    let prev_cfg = &configs[current_status.mode as usize];
                    let next_cfg = &configs[next_status.mode as usize];
                    let pulsed =
                        match_status_transition(current_status, next_status, prev_cfg, next_cfg);
                    current_status = next_status;
                    if !send_event(
                        tx,
                        ctx,
                        MonitorEvent::StatusChanged {
                            status: next_status,
                            pulsed,
                        },
                    ) {
                        return SessionExit::Stopped;
                    }
                }
                Ok(_) => {}
                Err(err) => return disconnect_with_cleanup(err, last_held),
            }
        }
    }

    SessionExit::Stopped
}
