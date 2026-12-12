# gsparta v1.0.0

First stable release of **gsparta**, a Linux CLI configuration tool for the **Logitech G300 / G300s** gaming mouse (`046d:c246`) written in Rust.

## Highlights

- **Strictly Read-Only Inspection**
  - Query the currently active hardware profile (`-a` / `--active`) without altering mouse state or LEDs.
  - Print a single onboard profile (`-p F3|F4|F5`) or all three at once (`-p all`, marking the active mode).
  - Scripting-friendly output modes: `--short` (bare mode name for Waybar/Polybar/scripts) and `--json`.
- **Full Onboard Profile Configuration**
  - Configure LED colour (`--colour`), USB polling rate (`--rate`: `125`/`250`/`500`/`1000` Hz), DPI slots 1–4 (`-A`..`-D`), default DPI slot (`--default-dpi`), and DPI shift (`--dpi-shift`, `--enable-dpi-shift`, `--no-dpi-shift`).
  - Remap all 9 programmable buttons (`-1`..`-9`, `--left`, `--right`, `--middle`, `--G1`..`--G9`) to mouse buttons (`Button1`–`Button11`), special actions (`ModeSwitch`, `DPICycle`, `DPIShift`, `DPIUp`, `DPIDown`, `DPIDefault`), modifiers, and USB HID keys (including `Num+` and `NONE`).
  - List all valid actions, modifiers, and HID keys offline via `--list-keys`.
- **Safe Hardware Writes**
  - Post-write read-back verification ensures flash writes succeeded.
  - Automatically restores the previously active profile after writes (when `--select` is not explicitly specified) so mouse LEDs stay on.
  - RAII USB interface handling detaches and automatically reattaches the Linux kernel HID driver on exit.
- **Backup, Restore & Factory Reset**
  - Export all onboard profiles to human-readable TOML (`--export <PATH|->`) and restore full or partial profiles (`--import <PATH>`).
  - Reset any profile or all profiles to stock Logitech G300s defaults (`--reset <F3|F4|F5|all>`).

## Installation

### Prebuilt Linux Binaries (`x86_64` & `aarch64`)

1. Download the tarball for your architecture and `SHA256SUMS.txt` from the release assets.
2. Verify the checksum:
   ```bash
   sha256sum -c --ignore-missing SHA256SUMS.txt
   ```
3. Extract and install:
   ```bash
   tar -xzf gsparta-v1.0.0-x86_64-unknown-linux-gnu.tar.gz
   cd gsparta-v1.0.0-x86_64-unknown-linux-gnu
   sudo install -Dm755 gsparta /usr/local/bin/gsparta
   ```

> **Runtime requirement**: `libusb-1.0` (`libusb-1.0-0` on Debian/Ubuntu, `libusb1` on Fedora, `libusb` on Arch).

### Install `udev` Permissions Rule

To run `gsparta` without `sudo`:

```bash
sudo cp contrib/99-logitech-g300s.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

### Build from Source

```bash
cargo install --git https://github.com/anditakaesar/gsparta --tag v1.0.0
```

## Quick Examples

```bash
# Check active profile (read-only)
gsparta --active
gsparta --active --short

# Inspect all profiles
gsparta --print all
gsparta --print F3 --json

# Modify F3 colour, rate, and buttons
gsparta --modify F3 --colour magenta --rate 1000 --G8 LeftCtrl+Tab --G9 LeftCtrl+LeftShift+Tab

# Backup and restore all onboard profiles as TOML
gsparta --export g300s-backup.toml
gsparta --import g300s-backup.toml
```

## Credits & License

`gsparta` is a Rust port based on [RatSlap](https://github.com/krayon/ratslap).
Licensed under **GPL-2.0-only**. See [LICENSE](LICENSE).

> `gsparta` is an independent, unofficial open-source project and is not affiliated with or endorsed by Logitech. Logitech and G300/G300s are trademarks of their respective owners.
