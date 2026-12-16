<p align="center">
  <img src="resources/app-icon.png" width="96" height="96" alt="Orbit icon">
</p>

<h1 align="center">Orbit</h1>

<p align="center">
  Generate TOTP and Steam Guard codes offline on Linux.<br>
  Sync with Proton Authenticator when you choose.
</p>

<p align="center">
  <a href="https://github.com/x0arch/orbit/releases/latest/download/orbit-x86_64.pkg.tar.zst"><b>Arch Linux</b></a> ·
  <a href="https://github.com/x0arch/orbit/releases/latest/download/orbit-debian-13-amd64.deb"><b>Debian 13</b></a> ·
  <a href="https://github.com/x0arch/orbit/releases">All&nbsp;downloads</a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#backups-and-recovery">Backups</a> ·
  <a href="#performance-on-linux">Benchmarks</a> ·
  <a href="LICENSE">License</a> ·
  <a href="https://github.com/x0arch/orbit/issues">Issues</a>
</p>

> [!WARNING]
> Orbit is an unofficial client with no affiliation to Proton AG. It uses Proton’s private API and identifies itself as the official Linux client. Proton may restrict access or change the API. Orbit has not undergone an independent security audit. Keep a separate backup and [test a restore](#backups-and-recovery) before relying on it.

![Orbit account cards with current and upcoming codes](docs/screenshots/main.png)

- Type to find an account. Click a card to copy the current code or **Next** to copy the upcoming one. Orbit clears the clipboard after 30 seconds if it still contains the copied code.
- Drag cards to reorder them. Right-click a card to edit or delete it.
- Choose a light, dark or automatic theme. Hide codes, change the digit style or turn off animations.
- Use the desktop keyring or set an app password. Orbit encrypts account data before writing it to SQLite.

## Install

### Debian 13 (amd64)

Download the Debian package above and run

```sh
sudo apt install ./orbit-debian-13-amd64.deb
```

### Arch Linux (x86_64)

Download the Arch package above and install it from the directory containing the file.

```sh
sudo pacman -U ./orbit-x86_64.pkg.tar.zst
```

To build the package yourself, install `base-devel` and run these commands from the repository root.

```sh
cd packaging/arch
makepkg -si
```

### First launch

Launch **Orbit** from the application menu or run `proton-authenticator-rs`. For the first launch, unlock a Secret Service keyring such as GNOME Keyring or KeePassXC with Secret Service integration enabled.

### Build from source

Use a recent stable Rust toolchain with Cargo, a C compiler, `pkg-config`, `glib-compile-resources` and development files for GTK 4.16+, Libadwaita 1.6+, Fontconfig and D-Bus. Interactive Proton sign-in also uses Python 3, PyGObject and WebKitGTK 6.0.

<details>
<summary>Development packages by distribution</summary>

Use a distribution release that provides the library versions above.

```sh
# Arch Linux
sudo pacman -S --needed base-devel rust pkgconf gtk4 libadwaita fontconfig dbus python-gobject webkitgtk-6.0

# Debian / Ubuntu
sudo apt install build-essential pkg-config libglib2.0-dev-bin libgtk-4-dev librsvg2-common libadwaita-1-dev libfontconfig1-dev libdbus-1-dev python3-gi gir1.2-webkit-6.0

# Fedora
sudo dnf install gcc pkgconf-pkg-config glib2-devel gtk4-devel libadwaita-devel fontconfig-devel dbus-devel python3-gobject webkitgtk6.0
```

</details>

To run from the repository root without installing anything system-wide, use

```sh
cargo run --locked --release -p auth-gtk --bin proton-authenticator
```

To install the binary, desktop entry and icon under `~/.local`, run `make install`. Remove them with `make uninstall`.

## Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+F` | Search accounts |
| `Ctrl+R` | Sync with Proton |
| `Ctrl+,` | Open Settings |
| `Esc` | Dismiss Settings |
| `Ctrl+L` | Lock the vault when an app password is enabled |

Your window manager’s close shortcut closes Orbit even with Settings open. Orbit has no tray icon or biometric unlock.

## Backups and recovery

![Orbit settings for sync, backups and appearance](docs/screenshots/settings.png)

Open **Settings → Manage your data** to import or export accounts. Orbit requests the desktop file chooser for files and backup folders, with a built-in GTK4 dialog available if the request fails.

- **Import** from 2FAS, Aegis, Bitwarden, Ente, LastPass, Proton Authenticator or Proton Pass. For Google Authenticator, select a PNG or JPEG containing the export QR code.
- **Export** an encrypted JSON backup with a password. An unencrypted export contains account secrets. Anyone with the file can generate your codes.
- **Automatic backups** keep the five most recent daily backups when enabled.

<details>
<summary>Test an encrypted backup with a disposable account</summary>

1. In a separate Linux user profile, stay signed out of Proton and create a dummy entry with a unique label and synthetic data.
2. Select **Export**, choose a test password, confirm with **Use this password** and save the JSON.
3. In a second empty profile, select **Import → Proton Authenticator**, choose the JSON and enter the export password.
4. Check that the label appears once and that both profiles show the same code during the same time interval. Keep your original vault intact.

</details>

Orbit stores local data in `$XDG_DATA_HOME/proton-authenticator/authenticator.db`, which defaults to `~/.local/share/proton-authenticator/authenticator.db`.

## Performance on Linux

Both clients displayed the same 23 synthetic accounts in three columns on a 165 Hz Wayland desktop. These numbers describe one machine and the versions shown.

| Measurement | [Proton Authenticator](https://proton.me/support/set-up-proton-authenticator-linux) 1.1.6 | Orbit 2.3.5-17 |
|---|---:|---:|
| Frames submitted per second during drag, median | 59.1 | 144.2 |
| Frame interval during drag, 95th percentile | 17.8 ms | 12.0 ms |
| Longest frame interval during drag | 76.5 ms | 17.1 ms |
| Estimated anonymous and shared resident memory | 425 MiB | 94 MiB |
| Executable size | 36.1 MiB | 16.6 MiB |

<details>
<summary>Method, individual runs and Settings results</summary>

**Setup** — Arch Linux, Hyprland, 2560 × 1440 at 165 Hz, Intel Core i5-11400F and NVIDIA GeForce RTX 3050. Each app ran separately in dark mode with an isolated profile and a 1269 × 1372 window. The official executable came from the Linux DEB. Orbit used the Arch package with `GSK_RENDERER=gl`. Orbit defaults to Cairo when the desktop leaves `GSK_RENDERER` unset.

| Three runs per client | Proton Authenticator | Orbit |
|---|---:|---:|
| Drag FPS | 57.7 / 59.1 / 59.1 | 130.7 / 148.8 / 144.2 |
| Longest gap in the 500 ms after clicking Settings | 49.5 / 53.6 / 51.4 ms | 25.1 / 49.3 / 117.2 ms |

Each drag used the same 430 pointer moves over 2.15 seconds. The counter tracked main-window Wayland commits with newly attached buffers. The compositor may display fewer frames. The table reports the median of three per-run 95th percentiles and the longest gap across all runs. The Settings sample can include idle time after the animation ends, so the 117.2 ms gap alone does not measure opening time.

The memory estimate sums `RssAnon` and `RssShmem` from `/proc/<pid>/status` across each process tree about six seconds after launch, including WebKit helpers. It excludes file-backed pages and may count shared pages more than once. Executable sizes exclude system libraries.

</details>

## Development

<details>
<summary>Workspace, tests and build checks</summary>

The workspace contains [vault and backup logic](crates/auth-core), [Proton sync](crates/auth-sync), the [GTK interface](crates/auth-gtk) and [vendored Proton crates](vendor).

```sh
cargo test --locked -p auth-core -p auth-sync
cargo check --locked -p auth-gtk --bins
```

<details>
<summary>Run the GTK checks with headless Weston</summary>

Start Weston in one terminal.

```sh
weston --backend=headless --renderer=pixman --no-config \
  --socket=wayland-authgtk-check --idle-time=0 --width=1600 --height=1200
```

In a second terminal, run the checks from the repository root. They use an in-memory database.

```sh
cargo build --locked -p auth-gtk --bin visual_check
export WAYLAND_DISPLAY=wayland-authgtk-check GDK_BACKEND=wayland
PROTON_CHECK_COMPONENTS_ONLY=1 ./target/debug/visual_check
PROTON_CHECK_TAG=verify ./target/debug/visual_check
PROTON_CHECK_STYLE_STATES=1 ./target/debug/visual_check
```

</details>

</details>

## License and credits

Orbit and the vendored Proton Rust crates use the [GNU GPL v3](LICENSE). [Inter](crates/auth-gtk/resources/fonts/Inter-LICENSE.txt) uses the SIL Open Font License 1.1. Service logos belong to their respective owners and identify accounts locally. Orbit’s application icon is original artwork.
