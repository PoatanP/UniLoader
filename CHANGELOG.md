# Changelog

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
