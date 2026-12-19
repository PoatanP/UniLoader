# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

## What gets signed

Only files built from this repository's source by its GitHub Actions
[release workflow](.github/workflows/release.yml) are signed:

- `UniLoader.exe` (the app, also shipped as `UniLoader-vX.Y.Z-windows-x64.exe` and inside the zip)
- `UniLoader-Setup-X.Y.Z.exe` (the installer)

Nothing built outside that workflow, and no third-party program, is signed with this certificate.

## Team and roles

- Committers and reviewers: [PoatanP](https://github.com/PoatanP)
- Approvers: [PoatanP](https://github.com/PoatanP)

Every signing request is approved by hand. Team members use multi-factor authentication on GitHub and SignPath.

## Privacy

UniLoader doesn't collect telemetry or analytics, and it never sends your files or personal data anywhere on its own. It only talks to these services, as part of the features you use:

- **Microsoft, Xbox Live and Mojang**: to sign you in with your Microsoft account and launch Minecraft.
- **Mojang (piston-meta, libraries, resources)**: to download Minecraft, its libraries, assets and Java.
- **Modrinth and CurseForge**: to search for and download mods and modpacks. CurseForge requests use the API key you enter.
- **Fabric, Quilt, Forge and NeoForge**: to download the mod loader an instance uses.

Sign-ins are stored only on your PC, in `%APPDATA%\UniLoader`.

## What UniLoader changes on your PC

- The installer puts UniLoader in `%LOCALAPPDATA%\Programs\UniLoader`, adds a Start menu shortcut (and a desktop shortcut if you choose), and registers an uninstaller under **Settings → Apps**. It needs no admin rights.
- UniLoader keeps its settings, accounts, instances and game files in `%APPDATA%\UniLoader`. Uninstalling removes the program and leaves that folder, so your worlds and packs are kept; delete it by hand to remove everything.
- To keep its taskbar icon up to date, UniLoader updates its own pinned taskbar and Start menu shortcuts.
