mod cli;

use std::process;

use cli::Action;
use gsparta::error::{Error, Result};
use gsparta::protocol::{Mode, ModeConfig};
use gsparta::usb::G300sDevice;

fn print_help() {
    println!(
        "{} {} - {}\n\
         Usage: gsparta [OPTIONS]\n\n\
         Options:\n  \
           -h, --help             Show this help message\n  \
           -V, --version          Show version information\n  \
           -a, --active           Print the currently active mode (read-only)\n  \
           -p, --print <MODE>     Print configuration for MODE (F3, F4, F5)\n  \
           -s, --select <MODE>    Select active MODE (F3, F4, F5)\n  \
           -m, --modify <MODE>    Load MODE for subsequent modifications\n  \
           -c, --colour <COLOUR>  Set LED colour (black, red, green, yellow, blue, magenta, cyan, white)\n  \
           -r, --rate <HZ>        Set report rate (125, 250, 500, 1000)\n  \
           -A..-D <DPI>           Set DPI slot 1..4 (250..4000)\n  \
           -F, --default-dpi <N>  Set default DPI slot (1..4)\n  \
           -S, --dpi-shift <DPI>  Set DPI shift value (250..4000)\n  \
           -U, --no-dpi-shift     Disable DPI shift",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_DESCRIPTION"),
    );
}

fn print_mode(mode: Mode, cfg: &ModeConfig) {
    println!("Printing Mode: {mode}");
    match cfg.colour() {
        Some(c) => println!("  Colour:              {c}"),
        None => println!("  Colour:              INVALID"),
    }
    match cfg.report_rate() {
        Some(r) => println!("  Report Rate:         {:>4}", r.hz()),
        None => println!("  Report Rate:           -1"),
    }
    for slot in 0..4 {
        if let Ok((dpi, is_def)) = cfg.dpi(slot) {
            let marker = if is_def { "(DEF)" } else { "     " };
            println!("  DPI #{}:        {marker} {dpi:>4}", slot + 1);
        }
    }
    let (shift_dpi, shift_enabled) = cfg.dpi_shift_raw();
    if shift_enabled {
        println!("  DPI Shift:           {shift_dpi}");
    } else {
        println!("  DPI Shift:           {shift_dpi} [DISABLED]");
    }
    for button in 1..=9 {
        let label = match button {
            1 => "Left Click (But1):   ".to_owned(),
            2 => "Right Click (But2):  ".to_owned(),
            3 => "Middle Click (But3): ".to_owned(),
            n => format!("G{n}:                  "),
        };
        let binding = cfg.format_button(button).unwrap_or_default();
        println!("  {label}{binding}");
    }
}

struct Session {
    device: Option<G300sDevice>,
    primed: bool,
    active_edit: Option<(Mode, ModeConfig)>,
}

impl Session {
    const fn new() -> Self {
        Self {
            device: None,
            primed: false,
            active_edit: None,
        }
    }

    fn open_device(&mut self) -> Result<&G300sDevice> {
        if self.device.is_none() {
            self.device = Some(G300sDevice::open()?);
        }
        Ok(self.device.as_ref().expect("device initialized above"))
    }

    fn primed_device(&mut self) -> Result<&G300sDevice> {
        if self.device.is_none() {
            self.device = Some(G300sDevice::open()?);
        }
        let dev = self.device.as_ref().expect("device initialized above");
        if !self.primed {
            dev.prime()?;
            self.primed = true;
        }
        Ok(dev)
    }

    fn flush_edit(&mut self) -> Result<()> {
        if let Some((mode, cfg)) = self.active_edit.take() {
            let dev = self.primed_device()?;
            println!("Saving Mode: {mode}");
            dev.save_mode(mode, &cfg)?;
        }
        Ok(())
    }
}

fn run() -> Result<()> {
    let actions = cli::parse_args()?;
    if actions.is_empty() {
        print_help();
        return Ok(());
    }

    let mut session = Session::new();

    for action in actions {
        match action {
            Action::Help => {
                print_help();
                return Ok(());
            }
            Action::Version => {
                println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Action::Active => {
                let mode = session.open_device()?.active_mode()?;
                println!("Active Mode: {mode}");
            }
            Action::Print(mode) => {
                let cfg = session.open_device()?.load_mode(mode)?;
                print_mode(mode, &cfg);
            }
            Action::Select(mode) => {
                session.flush_edit()?;
                let dev = session.primed_device()?;
                println!("Selecting Mode: {mode}");
                dev.select_mode(mode)?;
            }
            Action::Modify(mode) => {
                session.flush_edit()?;
                let dev = session.open_device()?;
                println!("Modifying Mode: {mode}");
                let cfg = dev.load_mode(mode)?;
                session.active_edit = Some((mode, cfg));
            }
            Action::SetColour(colour) => {
                let (_, cfg) = session
                    .active_edit
                    .as_mut()
                    .ok_or(Error::ModeNotSelected("--colour"))?;
                cfg.set_colour(colour);
            }
            Action::SetRate(rate) => {
                let (_, cfg) = session
                    .active_edit
                    .as_mut()
                    .ok_or(Error::ModeNotSelected("--rate"))?;
                cfg.set_report_rate(rate);
            }
            Action::SetDpi { slot, dpi } => {
                let (_, cfg) = session
                    .active_edit
                    .as_mut()
                    .ok_or(Error::ModeNotSelected("-A..-D"))?;
                cfg.set_dpi(slot, dpi)?;
            }
            Action::SetDefaultDpi(slot) => {
                let (_, cfg) = session
                    .active_edit
                    .as_mut()
                    .ok_or(Error::ModeNotSelected("--default-dpi"))?;
                cfg.set_default_dpi(slot)?;
            }
            Action::SetDpiShift(dpi) => {
                let (_, cfg) = session
                    .active_edit
                    .as_mut()
                    .ok_or(Error::ModeNotSelected("--dpi-shift"))?;
                cfg.set_dpi_shift(dpi)?;
            }
            Action::DisableDpiShift => {
                let (_, cfg) = session
                    .active_edit
                    .as_mut()
                    .ok_or(Error::ModeNotSelected("--no-dpi-shift"))?;
                cfg.disable_dpi_shift();
            }
        }
    }

    session.flush_edit()?;
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("ERROR: {err}");
        process::exit(1);
    }
}
