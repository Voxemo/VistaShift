<p align="center">
  <img src="app/assets/logo.png" alt="VistaShift logo" width="128">
</p>

<h1 align="center">VistaShift</h1>

<p align="center"><em>A fresh Bing wallpaper on your desktop every day — a tiny, private, open source app for Windows.</em></p>

<p align="center">
  <a href="https://github.com/Voxemo/VistaShift/releases/latest"><img alt="Download" src="https://img.shields.io/badge/Download-latest%20release-F24B6A?style=for-the-badge"></a>
</p>

<p align="center">
  <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue">
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-0078D6">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-DEA584">
  <img alt="No telemetry" src="https://img.shields.io/badge/telemetry-none-brightgreen">
  <a href="https://github.com/Voxemo/VistaShift/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/Voxemo/VistaShift?style=social"></a>
</p>

<p align="center">
  <img src="app/assets/demo-2026-12-25.gif" alt="VistaShift in its dark Twilight theme, then its light Daybreak theme: clicking through the recent pictures changes the big preview, its caption and the photographer credit" width="800">
</p>

VistaShift sets Bing's Picture of the Day as your Windows wallpaper, in the original 4K quality, and keeps doing it every day from the system tray. It is one small exe — no installer, no account, no ads, no tracking.

## Why you might like it

- **Today's picture, in 4K.** Downloads Bing's original 3840×2160 file (not the soft 1080p one) and sets it as your wallpaper. The feed follows your Windows region, so you get today's picture on time instead of yesterday's.
- **Set it and forget it.** Close the window and VistaShift keeps running quietly in the system tray, changing your wallpaper every day — even if you never restart your PC. With *Start with Windows* on, it launches hidden in the tray when you log in.
- **Recent pictures.** A scrollable strip of the last week's wallpapers with real thumbnails — click one to use it. Fully keyboard accessible.
- **Two looks.** Twilight (dark) and Daybreak (light), switched from the header. The title bar paints itself in the app's colours without touching your Windows theme.
- **Small and quiet.** About 6 MB, no console windows, no runtime to install. If you are offline, a generated wallpaper keeps things looking intentional.

## Your privacy comes first

VistaShift is built to do one job and stay out of your way.

- **No data collection.** No telemetry, no analytics, no crash reports, no accounts, no ads, no "phone home". Nothing is ever sent to the author or to any third party.
- **Only one server is contacted: Bing's.** The app fetches the daily picture list and the pictures from `www.bing.com` — exactly what a browser does when it shows Bing's home page. Bing sees the same thing it would see from your browser: your IP address and your region (used to pick the right daily picture). Nothing else leaves your PC.
- **No unnecessary browser pop-ups.** VistaShift never opens a browser by itself. *Open info in web browser* is off by default and only acts when you click its button.
- **Everything stays on your PC.** Settings and downloaded pictures live in `%APPDATA%\VistaShift`. The few registry entries it writes are listed below, are current-user only, and need no administrator rights.
- **Open source and auditable.** The whole app is a few thousand lines of Rust under the MIT license — read it, build it yourself, change it.

## Install

1. Download the Windows `.zip` from the [latest release](https://github.com/Voxemo/VistaShift/releases/latest).
2. Unzip it anywhere and run **VistaShift.exe**.
3. That's it. Turn on *Start with Windows* if you want it to run at log-in.

The exe is not code-signed yet, so Windows SmartScreen may warn you the first time: choose *More info*, then *Run anyway*. You can verify your download against the SHA-256 in the release notes.

**Using the tray.** Closing the window hides VistaShift in the notification area (it may sit under the `^` arrow — drag it onto the taskbar to keep it visible). Click the icon to open the window; right-click it to *Open* or *Exit*. Starting VistaShift again simply brings the running copy back. If you switch off *Get a new picture every day*, closing the window quits the app instead.

**Uninstall.** Switch off *Start with Windows*, choose *Exit* from the tray icon, then delete the exe and the `%APPDATA%\VistaShift` folder. To also remove the notification identity, delete the registry key `HKEY_CURRENT_USER\Software\Classes\AppUserModelId\Voxemo.VistaShift`. Windows keeps your last wallpaper until you change it in *Settings → Personalization*.

## How it works

- At start-up, on a new day, and every 15 minutes, a background thread asks Bing's feed whether a newer picture is out. When one is, it downloads the UHD version, saves it, and sets it as your wallpaper — even while the window is hidden in the tray.
- A picture you pick by hand is never overwritten by a re-check; only a genuinely new daily picture replaces it.
- Each saved picture gets a unique file name, so Windows always refreshes the wallpaper, and only the 14 newest are kept.

## Where things live

- Settings: `%APPDATA%\VistaShift\settings.json`
- Downloaded wallpapers: `%APPDATA%\VistaShift\` (the 14 newest pictures are kept), plus `icon.png` for the notification
- Windows registry, current user only:
  - *Start with Windows* → `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (value `VistaShift`)
  - Notification name and logo → `HKCU\Software\Classes\AppUserModelId\Voxemo.VistaShift`

## Build from source

You need a [Rust toolchain](https://rustup.rs), version 1.85 or newer (the project uses the 2024 edition).

```
cd app
cargo run --release
```

The app lands in `app/target/release/vista-shift.exe` with the VistaShift icon baked in.

### Command-line options

| Option | What it does |
| --- | --- |
| `--background` | Starts hidden in the system tray, without showing the window (what the *Start with Windows* entry uses). |
| `--screenshot <path>` | Opens unfocused at the bottom of the window stack and saves a PNG of the window to `<path>` — handy for docs and testing. |

For layout checks at different sizes, set `VISTASHIFT_WINDOW` before launching (for example `1280x800`).

### Tests

```
cd app
cargo test
```

The suite lives in its own folders, away from the production modules:

- `app/src/tests/` — unit tests, one file per module: app logic, components, theme tokens, widget helpers.
- `app/tests/` — integration tests against the public API, used exactly as an outside consumer would.

## Design

- An 8px spacing rhythm, 8–12px corner radii, and WCAG AA contrast in both themes.
- Vector icons drawn with primitives, crisp at any DPI (100–200% scaling).
- A fluid layout: an expanding main column plus a capped sidebar above ~900px, stacking vertically below it — no clipping, no horizontal scroll.
- Toggle switches instead of checkboxes, hover/focus/active states on everything, and visible focus rings for full keyboard navigation.

## Support the project

If VistaShift is useful to you and you use it every day, please **⭐ star the repository** — it costs nothing, and it helps other people find a wallpaper app that respects their privacy. Bug reports, ideas and pull requests are very welcome in the [issue tracker](https://github.com/Voxemo/VistaShift/issues).

## Good to know

VistaShift is an independent open source project and is not affiliated with or endorsed by Microsoft or Bing. The pictures belong to their photographers and owners; the credit for each one is shown in the app. They are downloaded for your personal desktop use, exactly like Bing's own wallpaper feature.

It is built and tested on Windows 11. The title bar matches the theme colours on Windows 11; on older Windows 10 builds it falls back to a matching light or dark title bar.

## License

MIT — see [LICENSE](LICENSE).
