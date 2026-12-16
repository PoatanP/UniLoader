# UniLoader

A fast, lean Minecraft mod and modpack manager written in Rust. No ads, no
premium tier, no accounts, no tracking. One small native executable.

## What it does

- **Keeps your existing CurseForge setup.** "Import from CurseForge" adopts the
  instance folders made by the CurseForge app *in place*. It only adds a
  `uniloader.json` next to `minecraftinstance.json`; nothing is moved or
  deleted, and the CurseForge app keeps working with the same folders.
- **One catalogue, two sources.** Search CurseForge and Modrinth together,
  filtered to the selected instance's Minecraft version and loader.
- **Install and update** mods (with required dependencies) from either source.
- **Modpacks:** install from either catalogue, import CurseForge `.zip` and
  Modrinth `.mrpack` files, and export any instance as a CurseForge-format zip
  that the CurseForge app can import.
- **Identify unknown jars** by hash/fingerprint so hand-added mods can be updated.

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
   Choose "Personal Microsoft accounts only". Under **Authentication**, turn on
   "Allow public client flows". Copy the **Application (client) ID**.
2. Ask Mojang to allow that id for the Minecraft API using their review form
   (<https://aka.ms/mce-reviewappid>). Approval can take a while.
3. Paste the id into UniLoader → Settings → Microsoft account, and sign in.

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

The interface follows the layout and colors of the open-source Modrinth app. UniLoader is not affiliated with Modrinth or CurseForge.
The Inter typeface (`crates/uniloader-app/assets/fonts`) is © The Inter Project Authors, under the SIL Open Font License 1.1 (see `OFL.txt` there).
