# gsparta

Linux CLI configuration tool and optional live GUI inspector for **Logitech G300 / G300s** mice (`046d:c246`), written in Rust.

The Logitech G300 and G300s share the same USB VID:PID (`046d:c246`) and store 3 onboard hardware profiles—known as **F3**, **F4**, and **F5**. Each mode stores its own LED colour, USB report rate, 4 DPI levels (plus default DPI and DPI shift), and 9 button bindings.

---

## Requirements

- **Linux** with `libusb-1.0` development libraries:
  - Debian / Ubuntu: `sudo apt install libusb-1.0-0-dev pkg-config`
  - Fedora: `sudo dnf install libusb1-devel pkgconf-pkg-config`
  - Arch Linux: `sudo pacman -S libusb pkgconf`
- **Rust toolchain** (edition 2024)
- **Write permission** to the Logitech G300/G300s USB device node (see [USB Permissions](#usb-permissions))

---

## Build & Install

```bash
# Build debug binary
cargo build

# Build optimized release binary
cargo build --release

# Install `gsparta` to ~/.cargo/bin
cargo install --path .
```

You can also run directly through Cargo without installing:

```bash
cargo run -- --active
```

### Optional GUI Inspector (`gsparta-gui`)

An optional read-only desktop GUI built with `egui` / `eframe` (`glow` OpenGL renderer) uses Linux `hidraw` (without detaching the kernel HID driver) to live-track the active hardware profile (`F3`, `F4`, or `F5`), live active DPI, LED colour, report rate, and all 9 button bindings (`Button1`–`G9`) mapped onto the G300s mouse outline—highlighting buttons in real time as you click them, even when the window is in the background.

![gsparta-gui live inspector showing Mode F4, 1000 Hz, 1500 DPI, and live Button1 click highlight](docs/1_Main_Feature.png)

```bash
# Run live against a connected Logitech G300 / G300s (strictly read-only, no refresh needed)
cargo run --features gui --bin gsparta-gui

# Preview the GUI offline with stock factory defaults (no mouse required)
cargo run --features gui --bin gsparta-gui -- --demo
cargo run --features gui --bin gsparta-gui -- --demo --mode F4

# Build release GUI binary
cargo build --release --features gui --bin gsparta-gui
```

The default `gsparta` CLI build does not compile or link any GUI dependencies unless `--features gui` is enabled.

---

## USB Permissions

By default on Linux, `/dev/bus/usb/<bus>/<dev>` is owned by `root:root` and not writable by regular users. Running `gsparta` without write access will fail with:

```text
ERROR: USB access denied (insufficient permissions for 046d:c246); install a udev rule or grant write access to the USB device node
```

### Option 1: Persistent `udev` rule (Recommended)

Install the bundled rule from [contrib/99-logitech-g300s.rules](contrib/99-logitech-g300s.rules):

```bash
sudo cp contrib/99-logitech-g300s.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

*(If `TAG+="uaccess"` is not supported on your distro, replace it with `GROUP="plugdev"` and ensure your user is in the `plugdev` group.)*

### Option 2: Temporary permission (resets on replug/reboot)

Find the bus and device numbers with `lsusb`:

```bash
lsusb -d 046d:c246
# Example output: Bus 008 Device 004: ID 046d:c246 Logitech, Inc. Gaming Mouse G300

sudo chmod 0666 /dev/bus/usb/008/004
```

---

## Usage

```text
gsparta [OPTIONS]
```

### Order-Dependent Flag Execution

Options are processed **left-to-right**:

1. Read-only commands (`--active`, `--print`, `--export`) never write to the mouse or alter its LED state.
2. `--modify <MODE>` loads `<MODE>` into an in-memory buffer.
3. Subsequent modification flags (`--colour`, `--rate`, `-A`..`-D`, `--default-dpi`, `--dpi-shift`, `--enable-dpi-shift`, `--no-dpi-shift`, `-1`..`-9`) mutate that loaded mode.
4. Pending edits are written back to hardware (with post-write read-back verification) before any `--print`, `--select`, `--modify`, `--reset`, `--export`, `--import`, or on exit.
5. After any write operation without an explicit `--select`, `gsparta` restores the previously active mode so the mouse LEDs remain on.

> [!NOTE]
> The mouse temporarily detaches from the kernel HID driver while `gsparta` communicates with it and reattaches automatically on exit (even on error). Saving a mode takes ~500 ms due to hardware write timing.

### Options Reference

#### Query & Output Options

| Short | Long | Argument | Description |
| :--- | :--- | :--- | :--- |
| `-h` | `--help` | — | Print help message and exit |
| `-V` | `--version` | — | Print version information and exit |
| — | `--list-keys` | — | List all valid mouse actions, modifiers, and USB HID keys |
| `-a` | `--active` | — | Print the currently active hardware mode (`F3`, `F4`, or `F5`); strictly read-only |
| `-p` | `--print` | `<MODE\|all>` | Read and print configuration for `F3`, `F4`, `F5`, or `all` (marks active mode) |
| — | `--short` | — | Concise output (e.g. bare `F3` for `--active`, useful for scripts/status bars) |
| — | `--json` | — | Format `--active` and `--print` output as JSON |

#### Profile Management

| Short | Long | Argument | Description |
| :--- | :--- | :--- | :--- |
| `-s` | `--select` | `<MODE>` | Switch the mouse's active hardware profile to `MODE` (`F3`, `F4`, or `F5`) |
| `-m` | `--modify` | `<MODE>` | Load `MODE` (`F3`, `F4`, or `F5`) for subsequent modification flags |
| — | `--reset` | `<MODE\|all>` | Reset `MODE` (or `all`) to stock Logitech G300s factory defaults |
| — | `--export` | `<PATH\|->` | Export `F3`, `F4`, and `F5` as TOML to `PATH` (or stdout with `-`); strictly read-only |
| — | `--import` | `<PATH>` | Import one or more profiles (`[f3]`, `[f4]`, `[f5]`) from a TOML file and save to hardware |

#### Mode Modification Options (must follow `--modify <MODE>`)

| Short | Long | Argument | Description |
| :--- | :--- | :--- | :--- |
| `-c` | `--colour`, `--color` | `<COLOUR>` | Set LED colour |
| `-r` | `--rate` | `<HZ>` | Set USB polling report rate in Hz |
| `-A`..`-D` | — | `<DPI>` | Set DPI slot #1..#4 |
| `-F` | `--default-dpi` | `<1..4>` | Set default DPI slot |
| `-S` | `--dpi-shift` | `<DPI>` | Set DPI shift value and enable DPI shift |
| `-E` | `--enable-dpi-shift` | — | Enable DPI shift keeping its previously stored DPI value |
| `-U` | `--no-dpi-shift` | — | Disable DPI shift (preserves stored DPI shift value) |
| `-1`..`-9` | `--left`, `--right`, `--middle`, `--G1`..`--G9` | `<BINDING>` | Bind button 1..9 to a mouse action, modifier(s), and/or HID key |

### Accepted Values

- **`<MODE>`** (case-insensitive): `F3`, `F4`, `F5` (or `all` for `--print` and `--reset`)
- **`<COLOUR>`** (case-insensitive): `black` (LED off), `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `white`
- **`<HZ>`**: `125`, `250`, `500`, `1000`
- **`<DPI>`**: Integer from `250` to `4000`, quantized down to 250 DPI hardware steps (`250`, `500`, `750`, ..., `4000`; values `>= 4000` map to `4000`)
- **`<BINDING>`** (case-insensitive, `+`-delimited): Combine zero or more modifiers (`LeftCtrl`, `LeftShift`, `LeftAlt`, `Super_L`, `RightCtrl`, `RightShift`, `RightAlt`, `Super_R`), an optional mouse action (`Button1`–`Button11`, `DPIUp`, `DPIDown`, `DPICycle`, `ModeSwitch`, `DPIShift`, `DPIDefault`), and/or a USB HID key (run `gsparta --list-keys` for the complete list), or `NONE` to unbind.

---

## Examples

### Check Currently Active Mode (Read-Only)

```bash
gsparta --active
# Active Mode: F5

# Bare output for scripts / Waybar / Polybar
gsparta --active --short
# F5

# JSON output
gsparta --active --json
# {"active":"F5"}
```

### Print Profiles

```bash
# Print a single profile
gsparta --print F3

# Print all 3 profiles (marks the active one)
gsparta --print all

# Print as JSON
gsparta --print F5 --json
gsparta --print all --json
```

Sample human-readable output:

```text
Printing Mode: F3
  Colour:              black
  Report Rate:          500
  DPI #1:               750
  DPI #2:              1000
  DPI #3:              1250
  DPI #4:        (DEF) 1500
  DPI Shift:           4000 [DISABLED]
  Left Click (But1):   Button1
  Right Click (But2):  Button2
  Middle Click (But3): Button3
  G4:                  Button6
  G5:                  Super_L + Tab
  G6:                  Button7
  G7:                  LeftAlt + Right
  G8:                  ModeSwitch
  G9:                  DPICycle
```

### Remap Buttons, LED Colour, Report Rate, and DPI

```bash
# Remap G8/G9 to browser tab switching and update LED colour
gsparta --modify F3 --colour magenta --G8 LeftCtrl+Tab --G9 LeftCtrl+LeftShift+Tab --print F3

# Configure DPI slots, default slot, and DPI shift
gsparta --modify F4 -A 500 -B 1000 -C 1500 -D 2500 --default-dpi 2 --dpi-shift 500

# Unbind a button
gsparta --modify F5 --G9 NONE
```

### Backup, Edit, and Restore Profiles via TOML

```bash
# Export all 3 onboard profiles to a TOML file (or `-` for stdout)
gsparta --export g300s-profiles.toml

# Restore profiles from TOML (you may also keep only [f3], [f4], or [f5] for partial import)
gsparta --import g300s-profiles.toml

# Reset a single profile (or `all`) to stock factory defaults
gsparta --reset F4
```

Example TOML profile format:

```toml
[f3]
colour = "cyan"
report_rate = 500
dpi = [500, 1000, 1500, 2500]
default_dpi = 2
dpi_shift = 4000
dpi_shift_enabled = false

[f3.buttons]
left = "Button1"
right = "Button2"
middle = "Button3"
g4 = "Button6"
g5 = "Button7"
g6 = "LeftCtrl"
g7 = "LeftAlt"
g8 = "ModeSwitch"
g9 = "DPICycle"
```

---

## Hardware Notes

- **Scroll wheel** up/down (buttons 4 and 5) cannot be remapped in hardware on the G300/G300s.

---

## Development

```bash
# Run unit and mock-transport integration tests (no mouse hardware required)
cargo test

# Run Clippy lints
cargo clippy --all-targets -- -D warnings

# Check formatting
cargo fmt -- --check
```

### Project Layout

- `src/protocol.rs` — 35-byte HID mode report codec (`Mode`, `Colour`, `ReportRate`, `ModeConfig`, factory defaults)
- `src/keys.rs` — Typed `ButtonBinding`, `ButtonAction`, `Modifiers`, and USB HID keyboard scan-code tables
- `src/profile.rs` — TOML & JSON profile snapshot serialization and validation
- `src/usb.rs` — `MouseTransport` trait and RAII `G300sDevice` wrapper over `rusb` (`libusb-1.0`)
- `src/cli.rs` — Order-preserving CLI argument parser (`lexopt`)
- `src/error.rs` — Typed error definitions (`thiserror`)
- `src/main.rs` — CLI session executor and mock-transport test suite
- `src/gui/` — Optional read-only `egui` inspector (`layout.rs`, `diagram.rs`, `matcher.rs`, `monitor.rs`, `reader.rs`, `app.rs`; behind `--features gui`)
- `src/hidraw.rs` — Non-intrusive Linux `hidraw` reader for live feature reports and input streams (behind `--features gui`)
- `src/bin/gsparta-gui.rs` — Entry point for the optional `gsparta-gui` binary (`--demo`, `--mode`)
- `assets/logitech_g300s_outline.svg` — Theme-tintable Logitech G300s vector outline used by `gsparta-gui`
- `contrib/99-logitech-g300s.rules` — Ready-to-install Linux `udev` rule

---

## Credits & License

`gsparta` is a Rust port based on [RatSlap](https://github.com/krayon/ratslap).

Licensed under the **GNU General Public License v2.0 only** (`GPL-2.0-only`). See [LICENSE](LICENSE) for full text.

> `gsparta` is an independent, unofficial open-source project and is not affiliated with or endorsed by Logitech. Logitech and G300/G300s are trademarks of their respective owners.
