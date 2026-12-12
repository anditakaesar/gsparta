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

/// Parse command-line arguments in left-to-right order.
pub fn parse_args() -> Result<Vec<Action>> {
    let mut parser = lexopt::Parser::from_env();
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
                let raw = parser.value()?.string()?;
                let hz: u16 = raw
                    .parse()
                    .map_err(|_| Error::InvalidReportRate(0))?;
                actions.push(Action::SetRate(ReportRate::from_hz(hz)?));
            }
            Short('A') => actions.push(parse_dpi_slot(0, parser.value()?.string()?)?),
            Short('B') => actions.push(parse_dpi_slot(1, parser.value()?.string()?)?),
            Short('C') => actions.push(parse_dpi_slot(2, parser.value()?.string()?)?),
            Short('D') => actions.push(parse_dpi_slot(3, parser.value()?.string()?)?),
            Short('F') | Long("default-dpi") => {
                let raw = parser.value()?.string()?;
                let slot: usize = raw.parse().map_err(|_| Error::InvalidDpiSlot(0))?;
                if !(1..=4).contains(&slot) {
                    return Err(Error::InvalidDpiSlot(slot));
                }
                actions.push(Action::SetDefaultDpi(slot - 1));
            }
            Short('S') | Long("dpi-shift") => {
                let raw = parser.value()?.string()?;
                let dpi: u16 = raw.parse().map_err(|_| Error::InvalidDpi(0))?;
                actions.push(Action::SetDpiShift(dpi));
            }
            Short('U') | Long("no-dpi-shift") => actions.push(Action::DisableDpiShift),
            _ => return Err(arg.unexpected().into()),
        }
    }

    Ok(actions)
}

fn parse_dpi_slot(slot: usize, raw: String) -> Result<Action> {
    let dpi: u16 = raw.parse().map_err(|_| Error::InvalidDpi(0))?;
    Ok(Action::SetDpi { slot, dpi })
}
