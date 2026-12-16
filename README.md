# UniLoader

A fast, lean Minecraft mod and modpack manager written in Rust. No ads, no
premium tier, no accounts, no tracking. One small native executable.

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

Microsoft only lets approved apps sign in to Minecraft, so you need your own
app id once:

1. In the Azure portal, go to **App registrations → New registration**.
   Choose "Personal Microsoft accounts only". Under **Authentication**, add a
   **Mobile and desktop applications** platform with the redirect URI
   `https://login.microsoftonline.com/common/oauth2/nativeclient`, and turn on
   "Allow public client flows". Copy the **Application (client) ID**.
2. Ask Mojang to allow that id for the Minecraft API using their review form
   (<https://aka.ms/mce-reviewappid>). Approval can take a while.
3. Paste the id into UniLoader → Settings → Account, and sign in.

Signing in opens a window with Microsoft's own sign-in page, like the official
launcher (it uses Edge WebView2, which is built into Windows 10 and 11). If that
window can't open, UniLoader falls back to showing a code to enter at
microsoft.com/link.

Tokens are stored only on your PC in `%APPDATA%\UniLoader\accounts.json`.

## Building

```
cargo build --release -p uniloader
```

The Windows build lands in `target/release/uniloader.exe`. CI builds it on every
push (see the `build` workflow artifacts).

## Layout

- `crates/uniloader-core`: instances, CurseForge/Modrinth clients, pack formats.
- `crates/uniloader-app`: the egui desktop app.

## Credits

- The UniLoader anvil logo (`crates/uniloader-app/assets/logo`) was made by
  the project's author. Settings → Appearance → App logo switches between the
  full-color and one-color versions, or your own picture. Logo colors recolors
  the anvil and the rings separately on either version.

- Video backgrounds are decoded with [OpenH264](https://github.com/cisco/openh264)
  (BSD-2-Clause, built from source) via the `openh264` and `mp4` crates.

The interface follows the layout and colors of the open-source Modrinth app. UniLoader is not affiliated with Modrinth or CurseForge.
The Inter typeface (`crates/uniloader-app/assets/fonts`) is © The Inter Project Authors, under the SIL Open Font License 1.1 (see `OFL.txt` there).
