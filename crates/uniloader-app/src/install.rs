//! Running UniLoader straight from a zip makes Windows start a throwaway
//! copy in Temp. Pins and shortcuts to that copy break once Windows cleans
//! up, so offer to put UniLoader in a permanent place.

use std::path::PathBuf;

/// True when this copy runs from the Temp folder (opened inside a zip).
pub fn running_from_temp() -> bool {
    let (Ok(exe), Some(temp)) = (std::env::current_exe(), std::env::temp_dir().canonicalize().ok()) else {
        return false;
    };
    let exe = exe.canonicalize().unwrap_or(exe);
    let lower = |p: &std::path::Path| p.to_string_lossy().to_lowercase();
    cfg!(windows) && lower(&exe).starts_with(&lower(&temp))
}

/// Where UniLoader installs itself: %LOCALAPPDATA%\Programs\UniLoader.
pub fn install_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs").join("UniLoader"))
}

/// Copy this exe to the install folder, add a Start menu shortcut, and start
/// the installed copy. The caller should then close this window.
pub fn install_and_relaunch() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = install_dir().ok_or("Couldn't find your local app data folder.")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    let dest = dir.join("UniLoader.exe");
    std::fs::copy(&exe, &dest).map_err(|e| format!("Couldn't copy UniLoader to {}: {e}", dest.display()))?;
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let lnk = PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\UniLoader.lnk");
        let _ = start_menu_shortcut(&dest, &lnk);
    }
    std::process::Command::new(&dest)
        .current_dir(&dir)
        .spawn()
        .map_err(|e| format!("Couldn't start the installed copy: {e}"))?;
    Ok(())
}

#[cfg(windows)]
fn start_menu_shortcut(target: &std::path::Path, lnk: &std::path::Path) -> windows::core::Result<()> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::{PropVariantChangeType, PROPVARIANT, PROPVAR_CHANGE_FLAGS};
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(dir) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        link.SetDescription(&HSTRING::from("Minecraft mod and modpack manager"))?;
        let store: IPropertyStore = link.cast()?;
        let mut id = PROPVARIANT::default();
        PropVariantChangeType(
            &mut id,
            &PROPVARIANT::from(crate::APP_USER_MODEL_ID),
            PROPVAR_CHANGE_FLAGS(0),
            windows::Win32::System::Variant::VT_LPWSTR,
        )?;
        store.SetValue(&PKEY_AppUserModel_ID, &id)?;
        store.Commit()?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(lnk.as_os_str()), true)
    }
}
