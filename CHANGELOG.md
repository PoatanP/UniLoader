# Changelog

## 0.2.1 (2026-12-19)

### Fixed
- Forge and NeoForge packs could still crash at start with "Modules minecraft and _1._21._1 export package…". UniLoader now leaves the plain Minecraft jar off the classpath for these loaders, since they load their own patched copy.

## 0.2.0 (2026-12-19)

### New
- **Installer.** `UniLoader-Setup-0.2.0.exe` installs UniLoader for your user (no admin prompt) with a Start menu entry, an optional desktop shortcut and an uninstaller.
- **Multiple accounts.** Sign in with as many Microsoft accounts as you like, pick which one plays in Settings → Account, or switch from the avatar in the sidebar.
- **Your own copy of imported packs.** Importing from CurseForge or the Modrinth App now copies the instance into UniLoader, so it keeps working even if the other app removes its files.
- **Faster first launch.** New and imported instances get Java, the loader, libraries and game assets ready in the background. Assets download alongside everything else, and Forge/NeoForge installs from the CurseForge app or the official launcher are reused instead of reinstalled.
- "Trouble signing in? Use a code in your browser instead" sign-in option.

### Fixed
- Forge and NeoForge packs crashed at start with "Modules minecraft and _1._21._1 export package…".
- Pasting the CurseForge API key did nothing. There's now also a Paste button, and the key is checked with CurseForge when saved.
- The top bar counts running games ("1 instance running", "2 instances running").
- Microsoft sign-in works (UniLoader is approved by Mojang). An email typed into the advanced app id box no longer breaks sign-in.
- Links in the app open in your browser.

## 0.1.0 (2026-12-17)

First release.

### Library and instances
- Import CurseForge app instances in place (nothing is moved; the CurseForge app keeps working).
- Import Modrinth App instances in place, with their icons, memory settings and play time.
- Import CurseForge `.zip` and Modrinth `.mrpack` modpacks; export any instance as a CurseForge-format zip.
- Identify hand-added jars by hash so they can be updated.

### Browse
- CurseForge and Modrinth in one search: modpacks, mods, resource packs, data packs and shaders.
- Sorting, paging and filters for category, environment, game version, loader and license.
- Install and update mods with their required dependencies.

### Install
- One portable .exe. If you open it from inside a zip, UniLoader offers to install itself to `%LOCALAPPDATA%\Programs\UniLoader` with a Start menu shortcut, so taskbar pins keep working.

### Playing
- Launches Minecraft itself: downloads Java from Mojang, installs Fabric, Quilt, Forge or NeoForge.
- Microsoft sign-in in a window with Microsoft's own page (WebView2), with a sign-in code as fallback. UniLoader ships its own Azure app id, so there is nothing to set up.
- Reuses libraries and assets other launchers already downloaded.

### Customization
- Dark, Light and OLED themes.
- Accent and tint colors from a color wheel, presets or hex, each optionally a two-color gradient.
- Picture, GIF or MP4 background with opacity, blur and invert. Videos loop and pause when UniLoader isn't in focus.
- The anvil logo in Complex or Simple style, or your own picture; the anvil and rings can be recolored separately.
- Themes: save the whole look under a name and switch between saved looks in one click.
- The taskbar, Alt+Tab and pinned taskbar icon follow your logo style and colors.
