use std::process;

use eframe::egui;
use gsparta::gui::app::GspartaApp;
use gsparta::protocol::Mode;
use lexopt::prelude::*;

#[derive(Debug, PartialEq, Eq)]
struct GuiArgs {
    demo: bool,
    mode: Mode,
    show_help: bool,
    show_version: bool,
}

fn parse_args() -> Result<GuiArgs, String> {
    parse_with(lexopt::Parser::from_env())
}

fn parse_with(mut parser: lexopt::Parser) -> Result<GuiArgs, String> {
    let mut args = GuiArgs {
        demo: false,
        mode: Mode::F3,
        show_help: false,
        show_version: false,
    };

    while let Some(arg) = parser.next().map_err(|e| e.to_string())? {
        match arg {
            Short('h') | Long("help") => args.show_help = true,
            Short('V') | Long("version") => args.show_version = true,
            Long("demo") => args.demo = true,
            Short('m') | Long("mode") => {
                let val = parser
                    .value()
                    .map_err(|e| e.to_string())?
                    .string()
                    .map_err(|e| e.to_string())?;
                args.mode = val
                    .parse()
                    .map_err(|e: gsparta::error::Error| e.to_string())?;
            }
            _ => return Err(arg.unexpected().to_string()),
        }
    }

    Ok(args)
}

fn print_help() {
    println!(
        "{name}-gui {version} - Read-only GUI inspector for Logitech G300/G300s mice\n\
         Usage: gsparta-gui [OPTIONS]\n\n\
         Options:\n  \
           -h, --help             Show this help message\n  \
           -V, --version          Show version information\n      \
               --demo             Preview layout offline using stock factory defaults (no USB access)\n  \
           -m, --mode <F3|F4|F5>  Initial profile to display in --demo mode (default: F3)",
        name = env!("CARGO_PKG_NAME"),
        version = env!("CARGO_PKG_VERSION"),
    );
}

fn main() -> eframe::Result {
    let args = match parse_args() {
        Ok(parsed) => parsed,
        Err(msg) => {
            eprintln!("ERROR: {msg}");
            process::exit(1);
        }
    };

    if args.show_help {
        print_help();
        return Ok(());
    }
    if args.show_version {
        println!("gsparta-gui {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("gsparta-gui")
            .with_title("gsparta — Logitech G300 / G300s")
            .with_inner_size([960.0, 680.0])
            .with_min_inner_size([520.0, 420.0]),
        ..Default::default()
    };

    eframe::run_native(
        "gsparta-gui",
        options,
        Box::new(move |cc| Ok(Box::new(GspartaApp::new(cc, args.demo, args.mode)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_demo_and_mode_flags() {
        let parsed = parse_with(lexopt::Parser::from_iter([
            "gsparta-gui",
            "--demo",
            "--mode",
            "f5",
        ]))
        .expect("valid args");
        assert_eq!(
            parsed,
            GuiArgs {
                demo: true,
                mode: Mode::F5,
                show_help: false,
                show_version: false,
            }
        );
    }

    #[test]
    fn rejects_invalid_mode_value() {
        let err = parse_with(lexopt::Parser::from_iter(["gsparta-gui", "--mode", "F9"]))
            .expect_err("invalid mode should error");
        assert!(err.contains("F9"));
    }
}
