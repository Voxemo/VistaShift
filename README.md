<p align="center">
  <img src="app/assets/logo.png" alt="VistaShift logo" width="128">
</p>

<h1 align="center">VistaShift</h1>

<p align="center"><em>Open source daily wallpaper changer for Windows — a fresh Bing background, every day.</em></p>

<p align="center">
  <img src="app/assets/screenshot-twilight.png" alt="VistaShift in the dark Twilight theme" width="640">
  <img src="app/assets/screenshot-daybreak.png" alt="VistaShift in the light Daybreak theme" width="640">
</p>

VistaShift is a small, open source daily wallpaper changer for Windows that keeps your desktop background fresh and dresses the whole window in a design of its own:

- **Today — from Bing.** Fetches Bing's Picture of the Day and sets it as your wallpaper automatically. If Bing hasn't published today's picture yet, it shows the newest one available and switches over by itself once today's appears.
- **Two looks, one identity.** Twilight (dark) and Daybreak (light), switched from the header. The title bar paints itself in the app's colours, so the chrome blends into the design without touching your Windows theme.
- **Lives in the system tray.** Close the window and VistaShift keeps running quietly in the tray, so your wallpaper still changes every day without a restart. Right-click the tray icon to open the window or exit; start it again and it simply brings the running copy back. With *Start with Windows* on, it launches hidden in the tray at log-in.
- **Original 4K quality.** Pictures are downloaded as Bing's original 3840×2160 file, not the soft 1080p version.
- **Recent pictures, with real thumbnails.** A scrollable strip of the week's wallpapers — wheel, drag or arrow buttons — each card showing the actual picture, and fully keyboard accessible.
- **Never offline-broken.** If the network fails, a generated wallpaper keeps things looking intentional.
- **Your settings, remembered.** Show info in the app, open the picture in a browser, auto-set the wallpaper, auto-update daily, and start with Windows — all saved between runs.
- **Single small exe.** No installer, no runtime to install. The icon and logo are embedded in the binary.

## Design

- An 8px spacing rhythm, 8–12px corner radii, and WCAG AA contrast in both themes.
- Vector icons drawn with primitives, crisp at any DPI (100–200% scaling).
- A fluid layout: an expanding main column plus a capped sidebar above ~900px, stacking vertically below it — no clipping, no horizontal scroll.
- Toggle switches instead of checkboxes, hover/focus/active states on everything, and visible focus rings for full keyboard navigation.

## Build and run

You need a [Rust toolchain](https://rustup.rs) (2021 edition or newer).

```
cd app
cargo run --release
```

The launchable app lands in `app/target/release/vista-shift.exe` with the VistaShift icon baked in.

## Command-line options

| Option | What it does |
| --- | --- |
| `--background` | Starts hidden in the system tray, without showing the window (what the *Start with Windows* entry uses). |
| `--screenshot <path>` | Opens unfocused at the bottom of the window stack and saves a PNG of the window to `<path>` — handy for docs and testing. |

## Where things live

- Settings: `%APPDATA%\VistaShift\settings.json`
- Downloaded wallpapers: `%APPDATA%\VistaShift\` (the 14 newest pictures are kept)
- Windows registry (current user only): the *Start with Windows* entry under `...\CurrentVersion\Run`, and a small notification identity under `Software\Classes\AppUserModelId\Voxemo.VistaShift` (the name and logo shown on the tray notification, with `icon.png` beside the settings).

## Development

```
cd app
cargo test
```

The suite lives in its own folders, away from the production modules:

- `app/src/tests/` — unit tests, one file per module: app logic, components, theme tokens, widget helpers.
- `app/tests/` — integration tests against the public API, used exactly as an outside consumer would.

For layout checks at different sizes, set `VISTASHIFT_WINDOW` before launching (e.g. `1280x800`).

## License

MIT — see [LICENSE](LICENSE).