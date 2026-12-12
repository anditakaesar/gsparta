#[cfg(test)]
use std::ffi::OsString;

use lexopt::prelude::*;

use gsparta::error::{Error, Result};
use gsparta::protocol::{Colour, Mode, ReportRate};

/// Sequential, order-dependent CLI operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Help,
    Version,
    Active,
    Print(Mode),
    Select(Mode),
    Modify(Mode),
    SetColour(Colour),
    SetRate(ReportRate),
    SetDpi { slot: usize, dpi: u16 },
    SetDefaultDpi(usize),
    SetDpiShift(u16),
    DisableDpiShift,
}

/// Parse command-line arguments from the process environment in left-to-right order.
pub fn parse_args() -> Result<Vec<Action>> {
    parse_with(lexopt::Parser::from_env())
}

/// Parse command-line arguments from an iterator (including `argv[0]` as the first element).
#[cfg(test)]
pub fn parse_from<I, T>(args: I) -> Result<Vec<Action>>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString>,
{
    parse_with(lexopt::Parser::from_iter(args))
}

fn parse_with(mut parser: lexopt::Parser) -> Result<Vec<Action>> {
    let mut actions = Vec::new();

    while let Some(arg) = parser.next()? {
        match arg {
            Short('h') | Long("help") => actions.push(Action::Help),
            Short('V') | Long("version") => actions.push(Action::Version),
            Short('a') | Long("active") => actions.push(Action::Active),
            Short('p') | Long("print") => {
                let mode: Mode = parser.value()?.string()?.parse()?;
                actions.push(Action::Print(mode));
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
            Short('U') | Long("no-dpi-shift") => actions.push(Action::DisableDpiShift),
            _ => return Err(arg.unexpected().into()),
        }
    }

    Ok(actions)
}

fn parse_u16(flag: &'static str, raw: String) -> Result<u16> {
    raw.parse()
        .map_err(|_| Error::InvalidNumber { flag, value: raw })
}

fn parse_dpi_slot(flag: &'static str, slot: usize, raw: String) -> Result<Action> {
    let dpi = parse_u16(flag, raw)?;
    Ok(Action::SetDpi { slot, dpi })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ordered_cli_sequence() {
        let actions = parse_from([
            "gsparta", "--active", "-m", "f3", "--color", "magenta", "-r", "1000", "-A", "500",
            "-F", "2", "-S", "750", "-U", "-p", "F3", "-s", "F4",
        ])
        .unwrap();

        assert_eq!(
            actions,
            vec![
                Action::Active,
                Action::Modify(Mode::F3),
                Action::SetColour(Colour::Magenta),
                Action::SetRate(ReportRate::Hz1000),
                Action::SetDpi { slot: 0, dpi: 500 },
                Action::SetDefaultDpi(1),
                Action::SetDpiShift(750),
                Action::DisableDpiShift,
                Action::Print(Mode::F3),
                Action::Select(Mode::F4),
            ]
        );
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
