mod cli;

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process;

use cli::{Action, ModeTarget, OutputFormat, ParsedCli};
use gsparta::error::{Error, Result};
use gsparta::keys::{BUTTON_ACTIONS, MODIFIERS, valid_hid_keys};
use gsparta::profile::{ModeJson, ProfileSnapshot, ProfilesFile};
use gsparta::protocol::{Mode, ModeConfig};
use gsparta::usb::{G300sDevice, MouseTransport};

fn write_help(out: &mut impl Write) -> io::Result<()> {
    writeln!(
        out,
        "{} {} - {}\n\
         Usage: gsparta [OPTIONS]\n\n\
         Query & Output Options:\n  \
           -h, --help                 Show this help message\n  \
           -V, --version              Show version information\n  \
               --list-keys            List all valid button actions, modifiers, and HID keys\n  \
           -a, --active               Print the currently active mode (read-only)\n  \
           -p, --print <MODE|all>     Print configuration for MODE (F3, F4, F5, or all)\n  \
               --short                Use concise output (e.g. bare mode name for --active)\n  \
               --json                 Format --active and --print output as JSON\n\n\
         Profile Management:\n  \
           -s, --select <MODE>        Select active MODE (F3, F4, F5)\n  \
           -m, --modify <MODE>        Load MODE for subsequent modification flags\n  \
               --reset <MODE|all>     Reset MODE (or all) to Logitech G300s factory defaults\n  \
               --export <PATH|->      Export all profiles as TOML to PATH (or stdout with '-')\n  \
               --import <PATH>        Import profiles from a TOML file and write to mouse\n\n\
         Mode Modification Options (must follow --modify <MODE>):\n  \
           -c, --colour <COLOUR>      Set LED colour (black, red, green, yellow, blue, magenta, cyan, white)\n  \
           -r, --rate <HZ>            Set report rate (125, 250, 500, 1000)\n  \
           -A..-D <DPI>               Set DPI slot 1..4 (250..4000)\n  \
           -F, --default-dpi <1..4>   Set default DPI slot\n  \
           -S, --dpi-shift <DPI>      Set DPI shift value (250..4000) and enable DPI shift\n  \
           -E, --enable-dpi-shift     Enable DPI shift keeping its stored DPI value\n  \
           -U, --no-dpi-shift         Disable DPI shift\n  \
           -1..9, --left, --right,\n  \
           --middle, --G4..--G9 <KEY> Bind button 1..9 (e.g. Button8, ModeSwitch, LeftCtrl+Tab, NONE)",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_DESCRIPTION"),
    )
}

fn write_key_list(out: &mut impl Write) -> io::Result<()> {
    writeln!(out, "Mouse Buttons & Actions:")?;
    for action in BUTTON_ACTIONS {
        writeln!(out, "  {action}")?;
    }

    writeln!(out, "\nModifiers:")?;
    for modifier in MODIFIERS {
        writeln!(out, "  {modifier}")?;
    }

    writeln!(out, "\nUSB HID Keys:")?;
    let mut line = String::from("  ");
    for key in valid_hid_keys() {
        if line.len() + key.len() + 2 > 78 && line.len() > 2 {
            writeln!(out, "{line}")?;
            line.clear();
            line.push_str("  ");
        }
        if line.len() > 2 {
            line.push_str(", ");
        }
        line.push_str(key);
    }
    if line.len() > 2 {
        writeln!(out, "{line}")?;
    }
    Ok(())
}

fn write_mode(
    out: &mut impl Write,
    mode: Mode,
    cfg: &ModeConfig,
    is_active: Option<bool>,
) -> io::Result<()> {
    match is_active {
        Some(true) => writeln!(out, "Printing Mode: {mode} (ACTIVE)")?,
        _ => writeln!(out, "Printing Mode: {mode}")?,
    }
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

fn execute<T, F>(parsed: ParsedCli, open_fn: F, out: &mut impl Write) -> Result<()>
where
    T: MouseTransport,
    F: FnOnce() -> Result<T>,
{
    if parsed.actions.is_empty() {
        let _ = write_help(out);
        return Ok(());
    }

    let format = parsed.format;
    let mut session = Session::new(open_fn);

    for action in parsed.actions {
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
            Action::ListKeys => {
                let _ = write_key_list(out);
                return Ok(());
            }
            Action::Active => {
                let mode = session.open_device()?.active_mode()?;
                match format {
                    OutputFormat::Human => {
                        let _ = writeln!(out, "Active Mode: {mode}");
                    }
                    OutputFormat::Short => {
                        let _ = writeln!(out, "{mode}");
                    }
                    OutputFormat::Json => {
                        let json = serde_json::to_string(&serde_json::json!({
                            "active": mode.to_string(),
                        }))?;
                        let _ = writeln!(out, "{json}");
                    }
                }
            }
            Action::Print(target) => {
                session.flush_edit(out)?;
                let dev = session.open_device()?;
                match target {
                    ModeTarget::Single(mode) => {
                        let cfg = dev.load_mode(mode)?;
                        match format {
                            OutputFormat::Json => {
                                let json = serde_json::to_string_pretty(&ModeJson::from_config(
                                    mode, &cfg, None,
                                ))?;
                                let _ = writeln!(out, "{json}");
                            }
                            OutputFormat::Human | OutputFormat::Short => {
                                let _ = write_mode(out, mode, &cfg, None);
                            }
                        }
                    }
                    ModeTarget::All => {
                        let active = dev.active_mode().ok();
                        let mut loaded = Vec::with_capacity(Mode::ALL.len());
                        for mode in Mode::ALL {
                            loaded.push((mode, dev.load_mode(mode)?));
                        }
                        match format {
                            OutputFormat::Json => {
                                let items: Vec<ModeJson> = loaded
                                    .iter()
                                    .map(|(mode, cfg)| {
                                        ModeJson::from_config(
                                            *mode,
                                            cfg,
                                            active.map(|a| a == *mode),
                                        )
                                    })
                                    .collect();
                                let json = serde_json::to_string_pretty(&items)?;
                                let _ = writeln!(out, "{json}");
                            }
                            OutputFormat::Human | OutputFormat::Short => {
                                for (mode, cfg) in &loaded {
                                    let _ = write_mode(out, *mode, cfg, active.map(|a| a == *mode));
                                }
                            }
                        }
                    }
                }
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
            Action::EnableDpiShift => {
                let (_, cfg) = session
                    .active_edit
                    .as_mut()
                    .ok_or(Error::ModeNotSelected("--enable-dpi-shift"))?;
                cfg.enable_dpi_shift();
            }
            Action::DisableDpiShift => {
                let (_, cfg) = session
                    .active_edit
                    .as_mut()
                    .ok_or(Error::ModeNotSelected("--no-dpi-shift"))?;
                cfg.disable_dpi_shift();
            }
            Action::SetButton { button, binding } => {
                let (_, cfg) = session
                    .active_edit
                    .as_mut()
                    .ok_or(Error::ModeNotSelected("-1..-9"))?;
                cfg.set_button(button, binding)?;
            }
            Action::Reset(target) => {
                session.flush_edit(out)?;
                let modes: &[Mode] = match target {
                    ModeTarget::Single(ref mode) => std::slice::from_ref(mode),
                    ModeTarget::All => &Mode::ALL,
                };
                let dev = session.primed_device()?;
                for &mode in modes {
                    let _ = writeln!(out, "Resetting Mode: {mode}");
                    let cfg = ModeConfig::factory_default(mode);
                    dev.save_mode(mode, &cfg)?;
                }
            }
            Action::Export(path) => {
                session.flush_edit(out)?;
                let dev = session.open_device()?;
                let file = ProfilesFile {
                    f3: Some(ProfileSnapshot::from_config(&dev.load_mode(Mode::F3)?)),
                    f4: Some(ProfileSnapshot::from_config(&dev.load_mode(Mode::F4)?)),
                    f5: Some(ProfileSnapshot::from_config(&dev.load_mode(Mode::F5)?)),
                };
                let toml_text = file.to_toml_string()?;
                if path == Path::new("-") {
                    let _ = write!(out, "{toml_text}");
                } else {
                    fs::write(&path, toml_text)?;
                    let _ = writeln!(out, "Exported profiles to {}", path.display());
                }
            }
            Action::Import(path) => {
                session.flush_edit(out)?;
                let content = fs::read_to_string(&path)?;
                let file = ProfilesFile::from_toml_str(&content)?;
                let configs = file.into_configs()?;
                let dev = session.primed_device()?;
                for (mode, cfg) in configs {
                    let _ = writeln!(out, "Importing Mode: {mode}");
                    dev.save_mode(mode, &cfg)?;
                }
            }
        }
    }

    session.finish(out)?;
    Ok(())
}

fn run() -> Result<()> {
    let parsed = cli::parse_args()?;
    let mut stdout = io::stdout().lock();
    execute(parsed, G300sDevice::open, &mut stdout)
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
        let parsed = cli::parse_from(["gsparta", "--active", "--print", "F5"]).unwrap();
        let mut out = Vec::new();

        execute(parsed, || Ok(MockTransport(Rc::clone(&state))), &mut out).unwrap();

        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Active Mode: F5\n"));
        assert!(text.contains("Printing Mode: F5\n"));

        assert_eq!(
            state.borrow().calls,
            vec![Call::ActiveMode, Call::LoadMode(Mode::F5)]
        );
    }

    #[test]
    fn active_short_and_json_formats() {
        let state = MockState::new(Mode::F4);
        let mut out = Vec::new();
        execute(
            cli::parse_from(["gsparta", "--active", "--short"]).unwrap(),
            || Ok(MockTransport(Rc::clone(&state))),
            &mut out,
        )
        .unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "F4\n");

        let mut out = Vec::new();
        execute(
            cli::parse_from(["gsparta", "--active", "--json"]).unwrap(),
            || Ok(MockTransport(Rc::clone(&state))),
            &mut out,
        )
        .unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "{\"active\":\"F4\"}\n");
    }

    #[test]
    fn print_all_marks_active_and_supports_json() {
        let state = MockState::new(Mode::F4);
        let mut out = Vec::new();
        execute(
            cli::parse_from(["gsparta", "--print", "all"]).unwrap(),
            || Ok(MockTransport(Rc::clone(&state))),
            &mut out,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Printing Mode: F3\n"));
        assert!(text.contains("Printing Mode: F4 (ACTIVE)\n"));
        assert!(text.contains("Printing Mode: F5\n"));

        let mut out = Vec::new();
        execute(
            cli::parse_from(["gsparta", "--print", "all", "--json"]).unwrap(),
            || Ok(MockTransport(Rc::clone(&state))),
            &mut out,
        )
        .unwrap();
        let val: serde_json::Value = serde_json::from_slice(&out).unwrap();
        let arr = val.as_array().unwrap();
        assert_eq!(arr.len(), 3);
        assert_eq!(arr[0]["mode"], "F3");
        assert_eq!(arr[0]["active"], false);
        assert_eq!(arr[1]["mode"], "F4");
        assert_eq!(arr[1]["active"], true);
        assert_eq!(arr[2]["mode"], "F5");
        assert_eq!(arr[2]["active"], false);
    }

    #[test]
    fn modify_buttons_and_enable_dpi_shift_flushes_and_restores_mode() {
        let state = MockState::new(Mode::F5);
        let parsed = cli::parse_from([
            "gsparta",
            "--modify",
            "F3",
            "--colour",
            "magenta",
            "--G6",
            "LeftCtrl+Tab",
            "--enable-dpi-shift",
            "--print",
            "F3",
        ])
        .unwrap();
        let mut out = Vec::new();

        execute(parsed, || Ok(MockTransport(Rc::clone(&state))), &mut out).unwrap();

        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("Saving Mode: F3\nPrinting Mode: F3\n  Colour:              magenta\n")
        );
        assert!(text.contains("  G6:                  LeftCtrl + Tab\n"));

        let st = state.borrow();
        assert_eq!(st.modes[Mode::F3 as usize].colour(), Some(Colour::Magenta));
        assert_eq!(st.modes[Mode::F3 as usize].dpi_shift(), Some(4000));
        assert_eq!(st.active, Mode::F5);
        assert_eq!(
            st.calls,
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
        let parsed = cli::parse_from([
            "gsparta", "--modify", "F3", "--colour", "red", "--select", "F3",
        ])
        .unwrap();
        let mut out = Vec::new();

        execute(parsed, || Ok(MockTransport(Rc::clone(&state))), &mut out).unwrap();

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
    fn reset_and_export_import_round_trip() {
        let state = MockState::new(Mode::F3);
        state.borrow_mut().modes[Mode::F4 as usize].set_colour(Colour::Red);

        // Export to temp file (strictly read-only)
        let tmp = std::env::temp_dir().join(format!("gsparta-test-{}.toml", std::process::id()));
        let mut out = Vec::new();
        execute(
            cli::parse_from(["gsparta", "--export", tmp.to_str().unwrap()]).unwrap(),
            || Ok(MockTransport(Rc::clone(&state))),
            &mut out,
        )
        .unwrap();
        assert!(
            !state.borrow().calls.contains(&Call::Prime),
            "--export must be strictly read-only"
        );

        // Reset F4 back to factory default (White)
        out.clear();
        execute(
            cli::parse_from(["gsparta", "--reset", "F4"]).unwrap(),
            || Ok(MockTransport(Rc::clone(&state))),
            &mut out,
        )
        .unwrap();
        assert_eq!(
            state.borrow().modes[Mode::F4 as usize].colour(),
            Some(Colour::White)
        );

        // Import exported file — restores F4 back to Red
        out.clear();
        execute(
            cli::parse_from(["gsparta", "--import", tmp.to_str().unwrap()]).unwrap(),
            || Ok(MockTransport(Rc::clone(&state))),
            &mut out,
        )
        .unwrap();
        assert_eq!(
            state.borrow().modes[Mode::F4 as usize].colour(),
            Some(Colour::Red)
        );

        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn list_keys_does_not_open_device() {
        let parsed = cli::parse_from(["gsparta", "--list-keys"]).unwrap();
        let mut out = Vec::new();
        execute(
            parsed,
            || -> Result<MockTransport> { unreachable!("--list-keys must not open USB") },
            &mut out,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("ModeSwitch"));
        assert!(text.contains("LeftCtrl"));
        assert!(text.contains("Num+"));
    }

    #[test]
    fn setter_without_modify_errors_without_opening_device() {
        let opened = Rc::new(RefCell::new(false));
        let opened_clone = Rc::clone(&opened);
        let parsed = cli::parse_from(["gsparta", "--colour", "red"]).unwrap();
        let mut out = Vec::new();

        let err = execute(
            parsed,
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
