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

## Building

```
cargo build --release -p uniloader
```

The Windows build lands in `target/release/uniloader.exe`. CI builds it on every
push (see the `build` workflow artifacts).

## Layout

- `crates/uniloader-core`: instances, CurseForge/Modrinth clients, pack formats.
- `crates/uniloader-app`: the egui desktop app.
