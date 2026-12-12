# gsparta

Linux CLI configuration tool for **Logitech G300 / G300s** mice (`046d:c246`), written in Rust.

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
cargo run -- --print F3
```

---

## USB Permissions

By default on Linux, `/dev/bus/usb/<bus>/<dev>` is owned by `root:root` and not writable by regular users. Running `gsparta` without write access will fail with:

```text
ERROR: USB error: Access denied (insufficient permissions)
```

### Option 1: Persistent `udev` rule (Recommended)

Grant your active desktop user session access automatically whenever the mouse is plugged in:

```bash
echo 'SUBSYSTEM=="usb", ATTR{idVendor}=="046d", ATTR{idProduct}=="c246", MODE="0660", TAG+="uaccess"' \
  | sudo tee /etc/udev/rules.d/99-logitech-g300s.rules
sudo udevadm control --reload-rules && sudo udevadm trigger
```

*(If `TAG+="uaccess"` is not supported on your distro, use `GROUP="plugdev"` instead and ensure your user is in the `plugdev` group.)*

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

1. `--modify <MODE>` loads `<MODE>` from the mouse into an in-memory buffer.
2. Subsequent modification flags (`--colour`, `--rate`, `-A`..`-D`, `--default-dpi`, `--dpi-shift`, `--no-dpi-shift`) mutate that loaded mode.
3. The modified mode is automatically written back to the mouse when you switch to another `--modify`, call `--select`, or when the command finishes.
4. Modification flags passed **before** `--modify <MODE>` will fail with an error.

> [!NOTE]
> The mouse temporarily detaches from the kernel HID driver while `gsparta` communicates with it and reattaches automatically on exit (even on error). Saving a mode takes ~500 ms due to hardware write timing.

### Options Reference

| Short | Long | Argument | Description |
| :--- | :--- | :--- | :--- |
| `-h` | `--help` | — | Print help message and exit |
| `-V` | `--version` | — | Print version information and exit |
| `-a` | `--active` | — | Print the currently active hardware mode (`F3`, `F4`, or `F5`); strictly read-only |
| `-p` | `--print` | `<MODE>` | Read and print configuration for `MODE` (`F3`, `F4`, or `F5`) |
| `-s` | `--select` | `<MODE>` | Switch the mouse's active hardware profile to `MODE` (`F3`, `F4`, or `F5`) |
| `-m` | `--modify` | `<MODE>` | Load `MODE` (`F3`, `F4`, or `F5`) for subsequent modification flags |
| `-c` | `--colour`, `--color` | `<COLOUR>` | Set LED colour for the currently modified mode |
| `-r` | `--rate` | `<HZ>` | Set USB polling report rate in Hz |
| `-A` | — | `<DPI>` | Set DPI slot #1 |
| `-B` | — | `<DPI>` | Set DPI slot #2 |
| `-C` | — | `<DPI>` | Set DPI slot #3 |
| `-D` | — | `<DPI>` | Set DPI slot #4 |
| `-F` | `--default-dpi` | `<1..4>` | Set which DPI slot (1–4) is active by default in this mode |
| `-S` | `--dpi-shift` | `<DPI>` | Set DPI shift value and enable DPI shift |
| `-U` | `--no-dpi-shift` | — | Disable DPI shift (preserves stored DPI shift value) |

### Accepted Values

- **`<MODE>`** (case-insensitive): `F3`, `F4`, `F5`
- **`<COLOUR>`** (case-insensitive): `black` (LED off), `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `white`
- **`<HZ>`**: `125`, `250`, `500`, `1000`
- **`<DPI>`**: Integer from `250` to `4000`, quantized down to 250 DPI hardware steps (`250`, `500`, `750`, ..., `4000`; values `>= 4000` map to `4000`)

---

## Examples

### Check Currently Active Mode (Read-Only)

```bash
gsparta --active
```

Sample output:

```text
Active Mode: F3
```

### Print Mode Configuration

```bash
gsparta --print F3
```

Sample output:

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

Print all three onboard profiles at once:

```bash
gsparta -p F3 -p F4 -p F5
```

### Switch Active Profile

```bash
gsparta --select F4
```

### Change LED Colour and Report Rate

```bash
gsparta --modify F3 --colour cyan --rate 1000
```

### Configure DPI Levels, Default Slot, and DPI Shift

```bash
gsparta --modify F3 -A 500 -B 1000 -C 1500 -D 2500 --default-dpi 2 --dpi-shift 500
```

Disable DPI shift on `F3`:

```bash
gsparta --modify F3 --no-dpi-shift
```

### Edit Multiple Modes, Select, and Verify

Because `--select` flushes any pending `--modify` before running, you can modify, activate, and inspect the saved state in one command:

```bash
gsparta --modify F3 --colour magenta --rate 500 --select F3 --print F3
```

---

## Current Limitations

- **Button remapping CLI flags** (`--1`..`--9`, `--listkeys`) are not yet implemented in the CLI. Existing button bindings are decoded and displayed by `--print` (and raw 3-byte button read/write APIs exist in the `gsparta::protocol` library module).
- **Scroll wheel** up/down (buttons 4 and 5) cannot be remapped in hardware on the G300/G300s.

---

## Development

```bash
# Run unit tests (no mouse hardware required)
cargo test

# Run Clippy lints
cargo clippy --all-targets -- -D warnings
```

### Project Layout

- `src/protocol.rs` — 35-byte HID mode report codec (`Mode`, `Colour`, `ReportRate`, `ModeConfig`) and unit tests
- `src/keys.rs` — Mouse button, modifier, and USB HID keyboard scan-code lookup tables
- `src/usb.rs` — RAII `G300sDevice` wrapper over `rusb` (`libusb-1.0`)
- `src/cli.rs` — Order-preserving CLI argument parser (`lexopt`)
- `src/error.rs` — Typed error definitions (`thiserror`)
- `src/main.rs` — CLI entrypoint

---

## Credits & License

`gsparta` is a Rust port based on [RatSlap](https://github.com/krayon/ratslap).

Licensed under the **GNU General Public License v2.0 only** (`GPL-2.0-only`). See [LICENSE](LICENSE) for full text.
