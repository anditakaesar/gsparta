mod cli;

use std::io::{self, Write};
use std::process;

use cli::Action;
use gsparta::error::{Error, Result};
use gsparta::protocol::{Mode, ModeConfig};
use gsparta::usb::{G300sDevice, MouseTransport};

fn write_help(out: &mut impl Write) -> io::Result<()> {
    writeln!(
        out,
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
    )
}

fn write_mode(out: &mut impl Write, mode: Mode, cfg: &ModeConfig) -> io::Result<()> {
    writeln!(out, "Printing Mode: {mode}")?;
    match cfg.colour() {
        Some(c) => writeln!(out, "  Colour:              {c}")?,
        None => writeln!(out, "  Colour:              INVALID")?,
    }
    match cfg.report_rate() {
        Some(r) => writeln!(out, "  Report Rate:         {:>4}", r.hz())?,
        None => writeln!(out, "  Report Rate:           -1")?,
    }
    for slot in 0..4 {
        if let Ok((dpi, is_def)) = cfg.dpi(slot) {
            let marker = if is_def { "(DEF)" } else { "     " };
            writeln!(out, "  DPI #{}:        {marker} {dpi:>4}", slot + 1)?;
        }
    }
    let (shift_dpi, shift_enabled) = cfg.dpi_shift_raw();
    if shift_enabled {
        writeln!(out, "  DPI Shift:           {shift_dpi}")?;
    } else {
        writeln!(out, "  DPI Shift:           {shift_dpi} [DISABLED]")?;
    }
    for button in 1..=9 {
        let label = match button {
            1 => "Left Click (But1):   ".to_owned(),
            2 => "Right Click (But2):  ".to_owned(),
            3 => "Middle Click (But3): ".to_owned(),
            n => format!("G{n}:                  "),
        };
        let binding = cfg.format_button(button).unwrap_or_default();
        writeln!(out, "  {label}{binding}")?;
    }
    Ok(())
}

struct Session<T, F> {
    open_fn: Option<F>,
    device: Option<T>,
    primed: bool,
    initial_active_mode: Option<Mode>,
    explicit_select: bool,
    active_edit: Option<(Mode, ModeConfig)>,
}

impl<T: MouseTransport, F: FnOnce() -> Result<T>> Session<T, F> {
    fn new(open_fn: F) -> Self {
        Self {
            open_fn: Some(open_fn),
            device: None,
            primed: false,
            initial_active_mode: None,
            explicit_select: false,
            active_edit: None,
        }
    }

    fn open_device(&mut self) -> Result<&T> {
        if self.device.is_none() {
            let open = self.open_fn.take().expect("open_fn called at most once");
            self.device = Some(open()?);
        }
        Ok(self.device.as_ref().expect("device initialized above"))
    }

    fn primed_device(&mut self) -> Result<&T> {
        if self.device.is_none() {
            let open = self.open_fn.take().expect("open_fn called at most once");
            self.device = Some(open()?);
        }
        let dev = self.device.as_ref().expect("device initialized above");
        if !self.primed {
            // Capture the active mode before `prime()` writes `0x03f1 [f1, 00]` (which
            // turns off LEDs) so we can restore the mode and LED state on exit if the
            // user did not explicitly invoke `--select`.
            self.initial_active_mode = dev.active_mode().ok();
            dev.prime()?;
            self.primed = true;
        }
        Ok(dev)
    }

    fn flush_edit(&mut self, out: &mut impl Write) -> Result<()> {
        if let Some((mode, cfg)) = self.active_edit.take() {
            let dev = self.primed_device()?;
            let _ = writeln!(out, "Saving Mode: {mode}");
            dev.save_mode(mode, &cfg)?;
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut impl Write) -> Result<()> {
        self.flush_edit(out)?;
        if self.primed
            && !self.explicit_select
            && let Some(mode) = self.initial_active_mode
            && let Some(dev) = self.device.as_ref()
        {
            dev.select_mode(mode)?;
        }
        Ok(())
    }
}

fn execute<T, F>(actions: Vec<Action>, open_fn: F, out: &mut impl Write) -> Result<()>
where
    T: MouseTransport,
    F: FnOnce() -> Result<T>,
{
    if actions.is_empty() {
        let _ = write_help(out);
        return Ok(());
    }

    let mut session = Session::new(open_fn);

    for action in actions {
        match action {
            Action::Help => {
                let _ = write_help(out);
                return Ok(());
            }
            Action::Version => {
                let _ = writeln!(
                    out,
                    "{} {}",
                    env!("CARGO_PKG_NAME"),
                    env!("CARGO_PKG_VERSION")
                );
                return Ok(());
            }
            Action::Active => {
                let mode = session.open_device()?.active_mode()?;
                let _ = writeln!(out, "Active Mode: {mode}");
            }
            Action::Print(mode) => {
                session.flush_edit(out)?;
                let cfg = session.open_device()?.load_mode(mode)?;
                let _ = write_mode(out, mode, &cfg);
            }
            Action::Select(mode) => {
                session.flush_edit(out)?;
                let dev = session.primed_device()?;
                let _ = writeln!(out, "Selecting Mode: {mode}");
                dev.select_mode(mode)?;
                session.explicit_select = true;
            }
            Action::Modify(mode) => {
                session.flush_edit(out)?;
                let dev = session.open_device()?;
                let _ = writeln!(out, "Modifying Mode: {mode}");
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

    session.finish(out)?;
    Ok(())
}

fn run() -> Result<()> {
    let actions = cli::parse_args()?;
    let mut stdout = io::stdout().lock();
    execute(actions, G300sDevice::open, &mut stdout)
}

fn main() {
    if let Err(err) = run() {
        eprintln!("ERROR: {err}");
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gsparta::protocol::Colour;

    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    enum Call {
        ActiveMode,
        Prime,
        SelectMode(Mode),
        LoadMode(Mode),
        SaveMode(Mode),
    }

    struct MockState {
        active: Mode,
        modes: [ModeConfig; 3],
        calls: Vec<Call>,
    }

    impl MockState {
        fn new(active: Mode) -> Rc<RefCell<Self>> {
            Rc::new(RefCell::new(Self {
                active,
                modes: [
                    ModeConfig::factory_default(Mode::F3),
                    ModeConfig::factory_default(Mode::F4),
                    ModeConfig::factory_default(Mode::F5),
                ],
                calls: Vec::new(),
            }))
        }
    }

    struct MockTransport(Rc<RefCell<MockState>>);

    impl MouseTransport for MockTransport {
        fn active_mode(&self) -> Result<Mode> {
            let mut st = self.0.borrow_mut();
            st.calls.push(Call::ActiveMode);
            Ok(st.active)
        }

        fn prime(&self) -> Result<()> {
            self.0.borrow_mut().calls.push(Call::Prime);
            Ok(())
        }

        fn select_mode(&self, mode: Mode) -> Result<()> {
            let mut st = self.0.borrow_mut();
            st.calls.push(Call::SelectMode(mode));
            st.active = mode;
            Ok(())
        }

        fn load_mode(&self, mode: Mode) -> Result<ModeConfig> {
            let mut st = self.0.borrow_mut();
            st.calls.push(Call::LoadMode(mode));
            Ok(st.modes[mode as usize].clone())
        }

        fn save_mode(&self, mode: Mode, config: &ModeConfig) -> Result<()> {
            let mut st = self.0.borrow_mut();
            st.calls.push(Call::SaveMode(mode));
            st.modes[mode as usize] = config.clone();
            Ok(())
        }
    }

    #[test]
    fn active_and_print_are_strictly_read_only() {
        let state = MockState::new(Mode::F5);
        let actions = cli::parse_from(["gsparta", "--active", "--print", "F5"]).unwrap();
        let mut out = Vec::new();

        execute(actions, || Ok(MockTransport(Rc::clone(&state))), &mut out).unwrap();

        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Active Mode: F5\n"));
        assert!(text.contains("Printing Mode: F5\n"));

        assert_eq!(
            state.borrow().calls,
            vec![Call::ActiveMode, Call::LoadMode(Mode::F5)]
        );
    }

    #[test]
    fn modify_flushes_before_print_and_restores_initial_mode() {
        let state = MockState::new(Mode::F5);
        let actions = cli::parse_from([
            "gsparta", "--modify", "F3", "--colour", "magenta", "--print", "F3",
        ])
        .unwrap();
        let mut out = Vec::new();

        execute(actions, || Ok(MockTransport(Rc::clone(&state))), &mut out).unwrap();

        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("Saving Mode: F3\nPrinting Mode: F3\n  Colour:              magenta\n")
        );
        assert_eq!(
            state.borrow().modes[Mode::F3 as usize].colour(),
            Some(Colour::Magenta)
        );
        assert_eq!(state.borrow().active, Mode::F5);
        assert_eq!(
            state.borrow().calls,
            vec![
                Call::LoadMode(Mode::F3),
                Call::ActiveMode,
                Call::Prime,
                Call::SaveMode(Mode::F3),
                Call::LoadMode(Mode::F3),
                Call::SelectMode(Mode::F5),
            ]
        );
    }

    #[test]
    fn explicit_select_skips_mode_restoration() {
        let state = MockState::new(Mode::F5);
        let actions = cli::parse_from([
            "gsparta", "--modify", "F3", "--colour", "red", "--select", "F3",
        ])
        .unwrap();
        let mut out = Vec::new();

        execute(actions, || Ok(MockTransport(Rc::clone(&state))), &mut out).unwrap();

        assert_eq!(state.borrow().active, Mode::F3);
        assert_eq!(
            state.borrow().calls,
            vec![
                Call::LoadMode(Mode::F3),
                Call::ActiveMode,
                Call::Prime,
                Call::SaveMode(Mode::F3),
                Call::SelectMode(Mode::F3),
            ]
        );
    }

    #[test]
    fn setter_without_modify_errors_without_opening_device() {
        let opened = Rc::new(RefCell::new(false));
        let opened_clone = Rc::clone(&opened);
        let actions = cli::parse_from(["gsparta", "--colour", "red"]).unwrap();
        let mut out = Vec::new();

        let err = execute(
            actions,
            || -> Result<MockTransport> {
                *opened_clone.borrow_mut() = true;
                unreachable!()
            },
            &mut out,
        )
        .unwrap_err();

        assert!(matches!(err, Error::ModeNotSelected("--colour")));
        assert!(!*opened.borrow());
    }
}
