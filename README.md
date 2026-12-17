<p align="center">
  <img src="docs/logo.png" width="128" alt="UniLoader logo">
</p>

<h1 align="center">UniLoader</h1>

<p align="center">
  A fast, lean Minecraft mod and modpack manager for Windows, written in Rust.<br>
  CurseForge and Modrinth in one app. No ads, no premium tier, no tracking.
</p>

<p align="center">
  <a href="https://github.com/PoatanP/UniLoader/releases/latest"><img src="https://img.shields.io/github/v/release/PoatanP/UniLoader?label=download" alt="Latest release"></a>
  <a href="https://github.com/PoatanP/UniLoader/actions/workflows/build.yml"><img src="https://github.com/PoatanP/UniLoader/actions/workflows/build.yml/badge.svg" alt="Build"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>

<p align="center">
  <img src="docs/screenshots/home.png" width="800" alt="UniLoader home page">
</p>

## Download

Get `UniLoader-vX.Y.Z-windows-x64.exe` from the
[latest release](https://github.com/PoatanP/UniLoader/releases/latest) and run
it. There is no installer: it's one portable executable (a `.zip` with the
readme and license is there too). `SHA256SUMS.txt` lists the checksums.
Keep the .exe in a permanent folder before pinning it. If you open it straight
from inside a zip, Windows runs a temporary copy, so UniLoader offers to install
itself to `%LOCALAPPDATA%\Programs\UniLoader` with a Start menu shortcut.

- **Needs:** Windows 10 or 11, 64-bit. The Microsoft sign-in window uses Edge
  WebView2, which Windows 10 and 11 already include.
- **SmartScreen:** the .exe isn't code-signed yet, so Windows may show
  "Windows protected your PC" the first time. Click **More info → Run anyway**.
- **Your data** lives in `%APPDATA%\UniLoader` (library, settings, themes,
  accounts, shared game files). Imported CurseForge and Modrinth instances stay
  where they are.

## Screenshots

Real Modrinth mods and modpacks, shown in a few of the looks you can give UniLoader.

| Browse (default) | Browse (sunset gradient, picture background) |
| --- | --- |
| ![Browse](docs/screenshots/browse.png) | ![Browse with a sunset look](docs/screenshots/browse-sunset.png) |
| **Library (picture background, purple accent)** | **Instance (ocean gradient, recolored simple logo)** |
| ![Library](docs/screenshots/library-bg.png) | ![Instance](docs/screenshots/instance-ocean.png) |
| **Home (OLED, gold accent and logo)** | **Home (gradient accent and tint)** |
| ![Home in gold](docs/screenshots/home-gold.png) | ![Home with gradients](docs/screenshots/home-grad.png) |
| **Browse (light theme)** | **Instance (default)** |
| ![Browse, light theme](docs/screenshots/browse-light.png) | ![Instance](docs/screenshots/instance.png) |
| **Settings → Themes** | **Logo colors** |
| ![Themes](docs/screenshots/settings-themes.png) | ![Logo colors](docs/screenshots/settings-logo.png) |

## What it does

- **Keeps your existing CurseForge setup.** "Import from CurseForge" adopts the
  instance folders made by the CurseForge app *in place*. It only adds a
  `uniloader.json` next to `minecraftinstance.json`; nothing is moved or
  deleted, and the CurseForge app keeps working with the same folders.
- **Keeps your Modrinth App instances too.** Settings → Import (or Library →
  Import → Modrinth App instances) reads the Modrinth App's instance list
  (`%APPDATA%\ModrinthApp\app.db`, read-only, from a temporary copy) and adopts
  those folders in place, with their icon, memory setting and play time. Your
  Modrinth sign-in is never read.
- **One catalogue, two sources.** Browse modpacks, mods, resource packs, data
  packs and shaders from CurseForge and Modrinth together, with sorting
  (relevance, downloads, followers, newest, updated), paging, and filters for
  category, environment, game version, loader and open-source license.
- **Install and update** mods (with required dependencies) from either source.
- **Modpacks:** install from either catalogue, import CurseForge `.zip` and
  Modrinth `.mrpack` files, and export any instance as a CurseForge-format zip
  that the CurseForge app can import.
- **Identify unknown jars** by hash/fingerprint so hand-added mods can be updated.
- **Make it yours:** pick any accent color (color wheel, presets or hex) and an
  optional background tint (each can be a two-color gradient), and put a
  picture, GIF or MP4 (H.264) video behind the app with adjustable opacity,
  blur and color inversion.
- **Themes:** Settings → Themes saves your whole look (color theme, accent and
  tint colors or gradients, background with its opacity, blur and invert, and
  the logo with its colors) as a named theme you can apply, update, rename or
  delete. Background files stay where they are, so keep them in place.
- **Settings like the Modrinth App's:** Dark, Light and OLED themes; Java
  installations per major version (install from Mojang, detect what's already
  on the PC, or browse); default memory, Java arguments and window size;
  download limits; and reuse of libraries and assets that the Modrinth App or
  the Minecraft Launcher already downloaded.

## CurseForge API key

CurseForge requires every third-party app to use an API key. Get a free one at
<https://console.curseforge.com/> and paste it into Settings. Modrinth works
without a key.

Some CurseForge authors don't allow their files to be downloaded by other apps.
UniLoader respects that: those mods are listed with a link to their page so you
can download them yourself and drop them into the instance's `mods` folder.

## Playing (Microsoft sign-in)

UniLoader launches the game itself: it downloads the right Java from Mojang,
installs Fabric, Quilt, Forge or NeoForge, and starts Minecraft with your
account. Shared game files live in `%APPDATA%\UniLoader\game`; each
instance folder is its own game directory (mods, configs, saves).

To play, click **Sign in with Microsoft** (Settings → Account, or just press
Play) and sign in with the account that owns Minecraft: Java Edition. Nothing
else to set up: UniLoader ships with its own Mojang-registered Azure app id.
Developers who want to use their own approved app can set its id under
Settings → Account → Advanced (it needs the redirect URI
`https://login.microsoftonline.com/common/oauth2/nativeclient`, personal
Microsoft accounts, and public client flows turned on).

Signing in opens a window with Microsoft's own sign-in page, like the official
launcher (it uses Edge WebView2, which is built into Windows 10 and 11). If that
window can't open, UniLoader falls back to showing a code to enter at
microsoft.com/link.

Tokens are stored only on your PC in `%APPDATA%\UniLoader\accounts.json`.

## Building from source

Install [Rust](https://rustup.rs/) (stable, MSVC toolchain on Windows), then:

```
cargo build --release -p uniloader
```

The build lands in `target/release/uniloader.exe`. Run the core tests with
`cargo test -p uniloader-core`. To render every screen to PNG without a window
(for design review):

```
cargo run -p uniloader --no-default-features --example screenshot -- screenshots
```

It uses generated sample icons. For real ones, point `UNILOADER_SHOT_DATA` at a
folder holding Modrinth search results (`mods.json`, `modpacks.json`,
`storage.json`, straight from `api.modrinth.com/v2/search`) and their icons as
`icons/<slug>.<ext>`.

CI builds Windows on every push (the `build` workflow's artifact). Pushing a
tag like `v0.2.0` runs the `release` workflow, which builds and publishes a
GitHub release with the .exe, a zip and checksums. Add the version's notes to
`CHANGELOG.md` and bump `version` in `Cargo.toml` first.

## Layout

- `crates/uniloader-core`: instances, CurseForge/Modrinth clients, pack formats.
- `crates/uniloader-app`: the egui desktop app.

## Reporting a problem

Open an [issue](https://github.com/PoatanP/UniLoader/issues/new/choose) with
the UniLoader version (bottom of the Settings sidebar) and what happened. Never
paste API keys or the contents of `accounts.json`.

## License

UniLoader is under the [MIT license](LICENSE).

## Credits

- The UniLoader anvil logo (`crates/uniloader-app/assets/logo`) was made by
  the project's author. Settings → Appearance → App logo switches between the
  full-color and one-color versions, or your own picture. Logo colors recolors
  the anvil and the rings separately on either version.

- Video backgrounds are decoded with [OpenH264](https://github.com/cisco/openh264)
  (BSD-2-Clause, built from source) via the `openh264` and `mp4` crates.

The interface follows the layout and colors of the open-source Modrinth app. UniLoader is not affiliated with Modrinth or CurseForge.
The Inter typeface (`crates/uniloader-app/assets/fonts`) is © The Inter Project Authors, under the SIL Open Font License 1.1 (see `OFL.txt` there).
