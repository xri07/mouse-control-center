# Mouse Control Center

[Italiano](README.it.md)

A lightweight Linux app for mice supported by [OpenRazer](https://openrazer.github.io).
It shows the mouse name and battery level, and lets you read and change DPI and polling rate (125, 500, 1000 Hz).

The interface is currently in Italian only.

Tested only with a Razer Viper V3 HyperSpeed (1532:00B8), OpenRazer 3.12.4, CachyOS and Hyprland (Wayland).
Other OpenRazer mice should show up, but have not been tested.

This is an independent project, not affiliated with or endorsed by Razer Inc.

## Installation

1. Install OpenRazer by following the [official guide](https://openrazer.github.io/#download). On Arch and derivatives:

   ```sh
   sudo pacman -S openrazer-daemon
   ```

   You also need the headers for your kernel, your user in the group named by the guide
   (`plugdev`; in the Arch 3.12.4 package the driver files belong to `openrazer`), and a reboot.

2. Install [Rust](https://www.rust-lang.org/tools/install), then:

   ```sh
   git clone https://github.com/xri07/mouse-control-center.git
   cd mouse-control-center
   ./install.sh
   ```

   This installs the app, its menu entry and its icon in `~/.local`. `~/.local/bin` must be in your `PATH`.

   To uninstall:

   ```sh
   rm ~/.local/bin/mouse-control-center \
      ~/.local/share/applications/mouse-control-center.desktop \
      ~/.local/share/icons/hicolor/scalable/apps/mouse-control-center.svg
   ```

## Usage

Open **Mouse Control Center** from your launcher, or run `mouse-control-center`.

- **DPI**: type a value and press Enter or "Applica" (Apply). Nothing reaches the mouse while you type.
- **Polling rate**: click the value you want.
- Data refreshes every 10 seconds and after every change, or every 2 seconds while the mouse is off or has just woken up.

## Known issues

- **The polling rate shown may be wrong at startup.** The daemon reports the last value it remembers
  without reading it back from the mouse. Click the value you want, even if already selected, to realign them.
- **A new battery takes about a minute to show 100%.** Right after waking up, the tested mouse briefly
  reports a false 100%, so the app shows the last known level until the reading can be trusted.
- **While the mouse is off and the app is open**, the OpenRazer driver logs timeouts to the kernel log.
- **"Il demone OpenRazer non risponde"** (the OpenRazer daemon is not responding): start it with
  `systemctl --user start openrazer-daemon`.
- The DPI you set applies to both axes and does not change the levels of the mouse's DPI button.

## Development

- `src/openrazer.rs`: D-Bus thread, independent of the GUI
- `src/gui.rs`: interface and its tests

```sh
cargo clippy --all-targets -- -D warnings
cargo test
# Really changes the mouse's DPI and polling rate, then restores the values reported by the daemon:
cargo test -- --ignored
```

## License

[GPL-3.0-or-later](LICENSE)
