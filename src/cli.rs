#[cfg(test)]
use std::ffi::OsString;
use std::path::PathBuf;
use std::str::FromStr;

use lexopt::prelude::*;

use gsparta::error::{Error, Result};
use gsparta::keys::ButtonBinding;
use gsparta::protocol::{Colour, Mode, ReportRate};

/// Output formatting mode for read commands (`--active`, `--print`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OutputFormat {
    #[default]
    Human,
    Short,
    Json,
}

/// Target mode specification accepting a single mode (`F3`/`F4`/`F5`) or `all`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeTarget {
    Single(Mode),
    All,
}

impl FromStr for ModeTarget {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        if s.eq_ignore_ascii_case("all") {
            Ok(Self::All)
        } else {
            Ok(Self::Single(s.parse()?))
        }
    }
}

/// Sequential, order-dependent CLI operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Help,
    Version,
    ListKeys,
    Active,
    Print(ModeTarget),
    Select(Mode),
    Modify(Mode),
    SetColour(Colour),
    SetRate(ReportRate),
    SetDpi { slot: usize, dpi: u16 },
    SetDefaultDpi(usize),
    SetDpiShift(u16),
    EnableDpiShift,
    DisableDpiShift,
    SetButton { button: u8, binding: ButtonBinding },
    Reset(ModeTarget),
    Export(PathBuf),
    Import(PathBuf),
}

/// Parsed CLI result combining global output options and sequential actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCli {
    pub format: OutputFormat,
    pub actions: Vec<Action>,
}

/// Parse command-line arguments from the process environment in left-to-right order.
pub fn parse_args() -> Result<ParsedCli> {
    parse_with(lexopt::Parser::from_env())
}

/// Parse command-line arguments from an iterator (including `argv[0]` as the first element).
#[cfg(test)]
pub fn parse_from<I, T>(args: I) -> Result<ParsedCli>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString>,
{
    parse_with(lexopt::Parser::from_iter(args))
}

fn parse_with(mut parser: lexopt::Parser) -> Result<ParsedCli> {
    let mut format = OutputFormat::Human;
    let mut actions = Vec::new();

    while let Some(arg) = parser.next()? {
        match arg {
            Short('h') | Long("help") => actions.push(Action::Help),
            Short('V') | Long("version") => actions.push(Action::Version),
            Long("list-keys") | Long("listkeys") => actions.push(Action::ListKeys),
            Long("short") => format = OutputFormat::Short,
            Long("json") => format = OutputFormat::Json,
            Short('a') | Long("active") => actions.push(Action::Active),
            Short('p') | Long("print") => {
                let target: ModeTarget = parser.value()?.string()?.parse()?;
                actions.push(Action::Print(target));
            }
            Short('s') | Long("select") => {
                let mode: Mode = parser.value()?.string()?.parse()?;
                actions.push(Action::Select(mode));
            }
            Short('m') | Long("modify") => {
                let mode: Mode = parser.value()?.string()?.parse()?;
                actions.push(Action::Modify(mode));
            }
            Short('c') | Long("colour") | Long("color") => {
                let colour: Colour = parser.value()?.string()?.parse()?;
                actions.push(Action::SetColour(colour));
            }
            Short('r') | Long("rate") => {
                let hz = parse_u16("--rate", parser.value()?.string()?)?;
                actions.push(Action::SetRate(ReportRate::from_hz(hz)?));
            }
            Short('A') => actions.push(parse_dpi_slot("-A", 0, parser.value()?.string()?)?),
            Short('B') => actions.push(parse_dpi_slot("-B", 1, parser.value()?.string()?)?),
            Short('C') => actions.push(parse_dpi_slot("-C", 2, parser.value()?.string()?)?),
            Short('D') => actions.push(parse_dpi_slot("-D", 3, parser.value()?.string()?)?),
            Short('F') | Long("default-dpi") => {
                let raw = parser.value()?.string()?;
                let slot: usize = raw.parse().map_err(|_| Error::InvalidNumber {
                    flag: "--default-dpi",
                    value: raw,
                })?;
                if !(1..=4).contains(&slot) {
                    return Err(Error::InvalidDpiSlot(slot));
                }
                actions.push(Action::SetDefaultDpi(slot - 1));
            }
            Short('S') | Long("dpi-shift") => {
                let dpi = parse_u16("--dpi-shift", parser.value()?.string()?)?;
                actions.push(Action::SetDpiShift(dpi));
            }
            Short('E') | Long("enable-dpi-shift") => actions.push(Action::EnableDpiShift),
            Short('U') | Long("no-dpi-shift") => actions.push(Action::DisableDpiShift),
            Short('1') | Long("left") | Long("G1") | Long("g1") => {
                actions.push(parse_button(1, parser.value()?.string()?)?);
            }
            Short('2') | Long("right") | Long("G2") | Long("g2") => {
                actions.push(parse_button(2, parser.value()?.string()?)?);
            }
            Short('3') | Long("middle") | Long("G3") | Long("g3") => {
                actions.push(parse_button(3, parser.value()?.string()?)?);
            }
            Short('4') | Long("G4") | Long("g4") => {
                actions.push(parse_button(4, parser.value()?.string()?)?);
            }
            Short('5') | Long("G5") | Long("g5") => {
                actions.push(parse_button(5, parser.value()?.string()?)?);
            }
            Short('6') | Long("G6") | Long("g6") => {
                actions.push(parse_button(6, parser.value()?.string()?)?);
            }
            Short('7') | Long("G7") | Long("g7") => {
                actions.push(parse_button(7, parser.value()?.string()?)?);
            }
            Short('8') | Long("G8") | Long("g8") => {
                actions.push(parse_button(8, parser.value()?.string()?)?);
            }
            Short('9') | Long("G9") | Long("g9") => {
                actions.push(parse_button(9, parser.value()?.string()?)?);
            }
            Long("reset") => {
                let target: ModeTarget = parser.value()?.string()?.parse()?;
                actions.push(Action::Reset(target));
            }
            Long("export") => {
                actions.push(Action::Export(PathBuf::from(parser.value()?)));
            }
            Long("import") => {
                actions.push(Action::Import(PathBuf::from(parser.value()?)));
            }
            _ => return Err(arg.unexpected().into()),
        }
    }

    Ok(ParsedCli { format, actions })
}

fn parse_u16(flag: &'static str, raw: String) -> Result<u16> {
    raw.parse()
        .map_err(|_| Error::InvalidNumber { flag, value: raw })
}

fn parse_dpi_slot(flag: &'static str, slot: usize, raw: String) -> Result<Action> {
    let dpi = parse_u16(flag, raw)?;
    Ok(Action::SetDpi { slot, dpi })
}

fn parse_button(button: u8, raw: String) -> Result<Action> {
    let binding: ButtonBinding = raw.parse()?;
    Ok(Action::SetButton { button, binding })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ordered_cli_sequence() {
        let parsed = parse_from([
            "gsparta",
            "--active",
            "-m",
            "f3",
            "--color",
            "magenta",
            "-r",
            "1000",
            "-A",
            "500",
            "-F",
            "2",
            "-S",
            "750",
            "-U",
            "-E",
            "--G6",
            "LeftCtrl+Tab",
            "-9",
            "Num+",
            "-p",
            "all",
            "-s",
            "F4",
        ])
        .unwrap();

        assert_eq!(parsed.format, OutputFormat::Human);
        assert_eq!(
            parsed.actions,
            vec![
                Action::Active,
                Action::Modify(Mode::F3),
                Action::SetColour(Colour::Magenta),
                Action::SetRate(ReportRate::Hz1000),
                Action::SetDpi { slot: 0, dpi: 500 },
                Action::SetDefaultDpi(1),
                Action::SetDpiShift(750),
                Action::DisableDpiShift,
                Action::EnableDpiShift,
                Action::SetButton {
                    button: 6,
                    binding: "LeftCtrl+Tab".parse().unwrap(),
                },
                Action::SetButton {
                    button: 9,
                    binding: "Num+".parse().unwrap(),
                },
                Action::Print(ModeTarget::All),
                Action::Select(Mode::F4),
            ]
        );
    }

    #[test]
    fn parses_output_formats_export_import_and_reset() {
        let parsed = parse_from([
            "gsparta",
            "--json",
            "--export",
            "profiles.toml",
            "--import",
            "profiles.toml",
            "--reset",
            "all",
            "--list-keys",
        ])
        .unwrap();

        assert_eq!(parsed.format, OutputFormat::Json);
        assert_eq!(
            parsed.actions,
            vec![
                Action::Export(PathBuf::from("profiles.toml")),
                Action::Import(PathBuf::from("profiles.toml")),
                Action::Reset(ModeTarget::All),
                Action::ListKeys,
            ]
        );

        let short = parse_from(["gsparta", "--active", "--short"]).unwrap();
        assert_eq!(short.format, OutputFormat::Short);
        assert_eq!(short.actions, vec![Action::Active]);
    }

    #[test]
    fn preserves_raw_invalid_numbers() {
        let err = parse_from(["gsparta", "--rate", "fast"]).unwrap_err();
        assert!(matches!(
            err,
            Error::InvalidNumber {
                flag: "--rate",
                ref value
            } if value == "fast"
        ));

        let err = parse_from(["gsparta", "-A", "abc"]).unwrap_err();
        assert!(matches!(
            err,
            Error::InvalidNumber {
                flag: "-A",
                ref value
            } if value == "abc"
        ));

        let err = parse_from(["gsparta", "--default-dpi", "5"]).unwrap_err();
        assert!(matches!(err, Error::InvalidDpiSlot(5)));
    }
}
