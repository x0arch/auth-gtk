# AuthGTK

<p align="left">
  <img src="resources/app-icon.png" width="72" height="72" alt="AuthGTK icon">
</p>

Find a two-factor code by typing an account name, copy it and return to your login. AuthGTK runs locally on Linux with optional Proton Authenticator sync.

> [!WARNING]
> **Unofficial client, not affiliated with Proton AG.** To sync, it identifies itself to Proton's servers as the official app, which Proton may restrict or block. Use at your own risk and keep a backup of your codes.
> - Cloud sync talks to Proton's undocumented/private API endpoints (`authenticator-api.proton.me`); upstream API changes can break sync without notice.
> - This codebase has **not** undergone an independent third-party security audit. Review the source code yourself before storing sensitive 2FA secrets.

## Try a restore before relying on backups

1. In a disposable Linux user account, stay signed out of Proton. Add one dummy entry with a unique label and test data unrelated to any real account.
2. Open **Settings** (`Ctrl+,`) → **Manage your data** → **Export**. Choose a test password, confirm it with **Use this password**, and save the encrypted JSON.
3. In a separate empty test profile, open **Settings** → **Manage your data** → **Import** → **Proton Authenticator**. Select the JSON and enter the export password.
4. Confirm the label appears exactly once and the two test entries show the same code during the same time interval. Keep your original vault intact throughout the check.

To check the file format with synthetic data alone, run the following from the repository root. This test checks a successful round trip and rejection of missing and incorrect passwords.

```bash
cargo test --locked -p auth-core backup::tests::test_official_encrypted_export_import_roundtrip
```

## Screenshots

| Main window | Settings |
|---|---|
| ![Main window](docs/screenshots/main.png) | ![Settings](docs/screenshots/settings.png) |

## Architecture and Footprint

The official Linux desktop version of Proton Authenticator (in [`ProtonMail/WebClients`](https://github.com/ProtonMail/WebClients)) wraps a React/TypeScript frontend in Tauri and WebKitGTK. AuthGTK replaces the persistent WebView UI with native GTK4 and Libadwaita widgets while keeping compatibility with Proton's sync protocol and JSON backup formats.

| Component | Official Proton Authenticator (Linux) | AuthGTK (`proton-authenticator-rs`) |
|---|---|---|
| UI layer | Tauri + React/TypeScript + WebKitGTK | Native Rust + GTK4 + Libadwaita (`GSK_RENDERER=cairo`) |
| WebView usage | Hosts the main UI | Used only in an ephemeral Python/WebKitGTK window during Proton sign-in, then closed |
| Local database | App-managed storage | Local SQLite encrypted with `AES-256-GCM` |
| Key protection | System storage / app lock | Linux Secret Service keyring or `Argon2id` password lock (`zeroize` on drop) |
| TOTP/crypto core | Shared `proton-authenticator` Rust crates | Vendored upstream `proton-authenticator` / `proton-pass-totp` crates + `auth-core` / `auth-sync` |
| Font & countdown | Web fonts + DOM/CSS | Embedded `InterVariable.ttf` (decompressed for Pango) + Cairo `TimerRing` |

### Measured Release Footprint

Measured on the stripped LTO release build (`cargo build --locked --release`) on x86_64 Linux running on headless Weston/Pixman (`GSK_RENDERER=cairo`) via `/proc/<pid>/smaps_rollup`:

- **Release binary size (`target/release/proton-authenticator`):** `11.25 MiB` (`11,794,392` bytes), including embedded `InterVariable.ttf`, SVG/PNG assets, and bundled SQLite.
- **Actual `proton-authenticator` binary (unlock window, isolated temp database):** `29.6 MiB PSS`, `16.5 MiB Private_Dirty`, `70.1 MiB RSS`.
- **3-card grid view (`visual_check`, 1080x720 window with 3 cards and loaded icons):** `49.2 MiB PSS`, `32.7 MiB Private_Dirty`, `99.4 MiB RSS`.

The official Tauri client was not installed or benchmarked on the same machine, so no official memory numbers are claimed here.

## Features and Differences

### Implemented

- **Proton E2EE Sync:** SRP verification, PGP/AES key hierarchy, and incremental/full entry sync (`authenticator/v1/entry`) compatible with official clients. Sync runs on startup, window focus, item changes, and `Ctrl+R`.
- **TOTP and Steam Guard:** `SHA1`, `SHA256`, `SHA512`; `6`, `7`, or `8` digits; `30s`, `60s`, or custom periods; deterministic Unix-epoch `CodeClock` that recovers from sleep/resume or clock jumps and re-checks the current interval on copy.
- **Card Grid:** Current and `Next` code preview on every card (click card to copy current code, click `Next` to copy the upcoming code with automatic clipboard clearing after 30 seconds), right-click `Edit`/`Delete`, type-to-search (`Ctrl+F`), and drag-and-drop reordering across 1 to 5 responsive columns.
- **Security and Backups:** Secret Service keyring mode or `Argon2id` app password lock; pressing `Ctrl+L` performs a full vault lock (zeroizing encryption keys, scrubbing cached card secrets/rows, halting background sync and backups, and clearing any copied code still in the clipboard). Local processes disable Linux core dumps (`PR_SET_DUMPABLE = 0`), enforce `0700`/`0600` directory/database permissions, and write automatic encrypted daily backups atomically (retaining the last 5 snapshots).
- **Import and Export:** Import support for 10 providers (*2FAS, Aegis, Authy, Bitwarden, Ente, Google Authenticator QR images via `rxing`, LastPass, Microsoft Authenticator, Proton Authenticator, Proton Pass*) and plain/encrypted JSON export compatible with Proton Authenticator.
- **Appearance:** `Hide codes`, `Digit style` (`Plain` / `Boxed`), and `Animate code change`.

### Differences from the Official App

- **Dark theme only:** Uses a fixed dark palette (`#1c1b22` / `#24222e`); light mode is not implemented.
- **No biometric unlock:** No `fprintd` or Polkit fingerprint prompt; unlock uses the system keyring or an `Argon2id` password.
- **QR import from image files:** Google Authenticator QR images (`png`/`jpg`) are decoded cleanly with `rxing` without spawning external screenshot tools.
- **No system tray icon:** The window closes normally without minimizing to a tray.
- **Streamlined Settings:** Omits official *Discover Proton apps*, diagnostic log viewers, and *About* subpages.

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+F` (or start typing) | Focus search and filter entries |
| `Ctrl+R` | Sync entries with Proton Account |
| `Ctrl+,` | Open Settings |
| `Ctrl+L` | Lock vault, zeroize in-memory keys & cached entries, and stop background sync (when App password is enabled) |

## Building and Installation

### Dependencies

- **Arch Linux:** `sudo pacman -S --needed rust pkgconf gtk4 libadwaita fontconfig python-gobject webkitgtk-6.0`
- **Debian / Ubuntu (Debian testing / Ubuntu 25.04+):** `sudo apt install cargo rustc pkg-config libgtk-4-dev libadwaita-1-dev libfontconfig1-dev python3-gi gir1.2-webkit-6.0`
- **Fedora:** `sudo dnf install cargo rust pkgconf-pkg-config gtk4-devel libadwaita-devel fontconfig-devel python3-gobject webkitgtk6.0`
- **Runtime:** GTK4 (`>= 4.16`), Libadwaita (`>= 1.6`), Fontconfig, a Secret Service keyring daemon (`gnome-keyring` or `keepassxc`), and `python-gobject` + `webkitgtk-6.0` (only when interactive Proton sign-in is used via `crates/auth-gtk/resources/login.py`).

### Build and Install from Source

```sh
cargo build --locked --release -p auth-gtk --bin proton-authenticator
./target/release/proton-authenticator

# Or install binary, .desktop entry, and icon to ~/.local (or PREFIX=/usr/local):
make install
```

### Arch Linux Package (`makepkg`)

```sh
cd packaging/arch
makepkg -si
```

This installs `/usr/bin/proton-authenticator-rs`, `io.github.x0arch.AuthGtk.desktop`, and the application icon (`io.github.x0arch.AuthGtk.png`). Because AuthGTK uses its own application ID (`io.github.x0arch.AuthGtk`), it does not conflict with official `proton-authenticator` packages.

### Data Storage

The encrypted SQLite database is stored at:

```text
$XDG_DATA_HOME/proton-authenticator/authenticator.db
# Default: ~/.local/share/proton-authenticator/authenticator.db
```

## Workspace Structure

- `crates/auth-core` — Encrypted SQLite vault (`AES-256-GCM`), `Argon2id` app lock, Secret Service keyring adapter, `CodeClock`, daily encrypted backups, and 10-provider import/export manager.
- `crates/auth-sync` — Proton API HTTP client (`rustls`), SRP-4 authentication, key verification, and bi-directional encrypted sync engine.
- `crates/auth-gtk` — GTK4/Libadwaita UI, Cairo `TimerRing` widgets, drag-and-drop grid, embedded `InterVariable.ttf` font loader, and the `visual_check` UI harness.
- `vendor/` — Vendored GPL-3.0 Proton Rust crates (`proton-authenticator`, `proton-pass-totp`, `proton-pass-derive`) for reproducible `--locked` builds.

## Testing

### Unit Tests

```sh
cargo test --locked -p auth-core -p auth-sync
```

### Headless GTK4 UI Harness (`weston`)

`visual_check` runs against an in-memory database with `NON_UNIQUE` application flags so it does not touch your local database or desktop windows:

```sh
weston --backend=headless --renderer=pixman --no-config \
  --socket=wayland-authgtk-check --idle-time=0 --width=1600 --height=1200
```

In another terminal:

```sh
cargo build --locked -p auth-gtk --bin visual_check
WAYLAND_DISPLAY=wayland-authgtk-check GDK_BACKEND=wayland \
  PROTON_CHECK_COMPONENTS_ONLY=1 ./target/debug/visual_check
WAYLAND_DISPLAY=wayland-authgtk-check GDK_BACKEND=wayland \
  PROTON_CHECK_TAG=verify ./target/debug/visual_check
WAYLAND_DISPLAY=wayland-authgtk-check GDK_BACKEND=wayland \
  PROTON_CHECK_STYLE_STATES=1 ./target/debug/visual_check
```

## License and Third-Party Assets

- **Application source code:** Licensed under `GPL-3.0-only` ([`LICENSE`](LICENSE)).
- **Vendored crates (`vendor/`):** Upstream Proton AG Rust crates (`proton-authenticator`, `proton-pass-totp`, `proton-pass-derive`) under `GPL-3.0`.
- **Font:** `InterVariable.ttf` is licensed under the SIL Open Font License 1.1 (see `crates/auth-gtk/resources/fonts/Inter-LICENSE.txt`).
- **Service icons (`crates/auth-gtk/resources/icons/`):** Third-party product logos and trademarks remain the property of their respective owners and are included solely for local entry identification.
- **App icon (`resources/app-icon.svg`, `resources/app-icon.png`):** Original artwork created for AuthGTK.
