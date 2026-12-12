# gsparta v2.0.0

Release **v2.0.0** introduces **`gsparta-gui`**, a live, strictly read-only desktop inspector for **Logitech G300 / G300s** mice (`046d:c246`) built with `egui 0.36` (`glow` OpenGL renderer) and Linux `hidraw`, alongside the existing lightweight `gsparta` CLI.

## What's New in v2.0.0

- **Live Read-Only GUI Inspector (`gsparta-gui`)**
  - Visualizes the active hardware profile (`F3`, `F4`, or `F5`), live cycled DPI, LED colour, USB polling rate, DPI slots (marking both **Active** and stored **Default**), DPI shift, and all 9 button bindings (`Button1`–`G9`) anchored to a traced Logitech G300s SVG outline.
  - Adapts automatically to system Dark and Light themes and switches cleanly between wide 3-column callout layout and compact scrollable layout on narrow screens or high zoom.
- **Zero-Refresh Live `hidraw` Monitoring**
  - Reads feature reports (`0xF0`, `0xF3`–`0xF5`) and live input streams via Linux `/dev/hidraw*` without detaching the kernel `usbhid` driver—no cursor freezes and no manual refresh button needed.
  - Automatically follows hardware `ModeSwitch` and `DPICycle` changes in real time and auto-reconnects after unplug/replug or external CLI `gsparta --modify` commands.
  - Decodes live active DPI slot from `0x03f0` (`DeviceStatus`) separately from the stored flash default DPI slot.
- **Real-Time Button Click Highlighting**
  - Highlights pressed buttons (`Button1`–`G9`) on both the mouse SVG markers and callout cards with a brief flash decay—including when the GUI window is in the background.
  - Matches mouse actions (`Button1`–`Button11`), keyboard/modifier bindings scoped strictly to the G300s `input1` HID stream, and inferred `ModeSwitch` / `DPICycle` status-transition pulses.
- **Offline Demo Preview (`--demo`)**
  - Preview all 3 stock profiles (`F3`, `F4`, `F5`) and click-flash animations without a connected mouse via `gsparta-gui --demo` (or `--demo --mode F4`).
- **Lean Optional Packaging & Updated `udev` Rules**
  - GUI dependencies are gated behind `--features gui` (`glow` OpenGL renderer), keeping the default `gsparta` CLI build lightweight with zero GUI dependencies.
  - Updated `contrib/99-logitech-g300s.rules` to grant `uaccess` on both `SUBSYSTEM=="usb"` and `SUBSYSTEM=="hidraw"`.

## Installation

### Prebuilt Linux Binaries (`x86_64` & `aarch64`)

Each release archive includes both `gsparta` (CLI) and `gsparta-gui` (GUI inspector):

1. Download the tarball for your architecture and `SHA256SUMS.txt` from the release assets.
2. Verify the checksum:
   ```bash
   sha256sum -c --ignore-missing SHA256SUMS.txt
   ```
3. Extract and install:
   ```bash
   tar -xzf gsparta-v2.0.0-x86_64-unknown-linux-gnu.tar.gz
   cd gsparta-v2.0.0-x86_64-unknown-linux-gnu
   sudo install -Dm755 gsparta /usr/local/bin/gsparta
   sudo install -Dm755 gsparta-gui /usr/local/bin/gsparta-gui
   ```

> **Runtime requirements**:
> - `gsparta` (CLI): `libusb-1.0` (`libusb-1.0-0` on Debian/Ubuntu, `libusb1` on Fedora, `libusb` on Arch).
> - `gsparta-gui` (GUI): Wayland or X11 with OpenGL (`glow`).

### Install / Update `udev` Permissions Rule

> **Upgrading from v1.0.0**: Reinstall `contrib/99-logitech-g300s.rules` so non-root access is granted to both USB and `hidraw` interfaces for live GUI monitoring.

```bash
sudo cp contrib/99-logitech-g300s.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

### Build from Source

```bash
# CLI only (zero GUI dependencies)
cargo install --git https://github.com/anditakaesar/gsparta --tag v2.0.0 --bin gsparta

# Live GUI inspector (requires Rust 1.95+)
cargo install --git https://github.com/anditakaesar/gsparta --tag v2.0.0 --features gui --bin gsparta-gui
```

## Quick Examples

```bash
# Launch live read-only GUI inspector
gsparta-gui

# Preview GUI offline without a connected mouse
gsparta-gui --demo --mode F4

# Check active profile via CLI (read-only)
gsparta --active
gsparta --active --short

# Modify F3 colour, rate, and buttons via CLI
gsparta --modify F3 --colour magenta --rate 1000 --G8 LeftCtrl+Tab --G9 LeftCtrl+LeftShift+Tab

# Backup and restore all onboard profiles as TOML
gsparta --export g300s-backup.toml
gsparta --import g300s-backup.toml
```

## Credits & License

`gsparta` is a Rust port based on [RatSlap](https://github.com/krayon/ratslap).
Licensed under **GPL-2.0-only**. See [LICENSE](LICENSE).

> `gsparta` is an independent, unofficial open-source project and is not affiliated with or endorsed by Logitech. Logitech and G300/G300s are trademarks of their respective owners.
