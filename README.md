<p align="center">
  <img src="app/assets/logo.png" alt="VistaShift logo" width="128">
</p>

<h1 align="center">VistaShift</h1>

<p align="center"><em>Open source wallpaper refresher — a fresh desktop background, every day.</em></p>

VistaShift is a small Windows desktop app that keeps your wallpaper up to date:

- **Today — from Bing.** Fetches Bing's Picture of the Day and sets it as your wallpaper automatically. If Bing hasn't published today's picture yet, it checks back later instead of showing a stale one.
- **Old — your app.** A built-in bridge scene from the app's first version, always available offline.
- **Never offline-broken.** If the network fails, a generated gradient wallpaper keeps things looking intentional.
- **Your settings, remembered.** Show info in the app, open the picture in a browser, auto-set the wallpaper, auto-update daily, and start with Windows — all saved between runs.
- **Single small exe.** No installer, no runtime to install. The icon and logo are embedded in the binary.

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
| `--screenshot <path>` | Opens unfocused at the bottom of the window stack and saves a PNG of the window to `<path>` — handy for docs and testing. |

## Where things live

- Settings: `%APPDATA%\VistaShift\settings.json`
- Downloaded wallpapers: `%APPDATA%\VistaShift\` (one JPEG per picture date)

## Development

```
cd app
cargo test
```

The test suite covers date handling, feed parsing, wallpaper choice, status
wording, generated scenes, picture saving, and the branding itself.

## License

MIT — see [LICENSE](LICENSE).