//! Sets the window's big icon (taskbar, Alt+Tab) on Windows, which egui
//! leaves to the .exe's built-in icon.

use std::cell::Cell;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIcon, DestroyIcon, SendMessageW, HICON, ICON_BIG, ICON_SMALL, WM_SETICON,
};

thread_local! {
    /// Icons we made, freed once Windows no longer uses them.
    static OURS: Cell<[HICON; 2]> = const { Cell::new([0, 0]) };
}

pub fn set(frame: &eframe::Frame, icon: &egui::IconData) {
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else { return };
    let hwnd = h.hwnd.get();
    let Some(img) = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba.clone()) else { return };
    let big = make(&img, 64);
    let small = make(&img, 32);
    if big == 0 || small == 0 {
        return;
    }
    unsafe {
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, big);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, small);
    }
    let old = OURS.with(|o| o.replace([big, small]));
    for h in old {
        if h != 0 {
            unsafe { DestroyIcon(h) };
        }
    }
}

fn make(img: &image::RgbaImage, size: u32) -> HICON {
    let img = image::imageops::resize(img, size, size, image::imageops::FilterType::Lanczos3);
    let mut bgra = img.into_raw();
    let mut and_mask = Vec::with_capacity(bgra.len() / 4);
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
        and_mask.push(px[3].wrapping_sub(u8::MAX));
    }
    unsafe { CreateIcon(0, size as i32, size as i32, 1, 32, and_mask.as_ptr(), bgra.as_ptr()) }
}

/// UniLoader's taskbar identity. Pinned shortcuts and the window share it,
/// so Windows groups them and takes the icon from UniLoader.
pub const APP_ID: &str = uniloader_ui::APP_USER_MODEL_ID;

/// Call before the window opens.
pub fn set_process_app_id() {
    use windows::core::HSTRING;
    let _ = unsafe { windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_ID)) };
}

/// Make the taskbar, pinned or not, use `icon`: save it as an .ico file,
/// point the window's relaunch icon at it (Windows uses that when the app
/// is pinned), and repoint taskbar shortcuts that are already pinned.
pub fn set_shell_icon(frame: &eframe::Frame, icon: &egui::IconData) {
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else { return };
    let Some(ico) = write_ico(icon) else { return };
    let Ok(exe) = std::env::current_exe() else { return };
    unsafe {
        use windows::Win32::System::Com::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // A copy running from Temp mustn't become what pins relaunch.
        if !uniloader_ui::install::running_from_temp() {
            if let Err(e) = window_props(h.hwnd.get(), &exe, &ico) {
                log(&format!("couldn't set the window's relaunch icon: {e}"));
            }
        }
        let changed = repoint_pinned(&exe, &ico);
        use windows::Win32::UI::Shell::*;
        for lnk in &changed {
            let w = windows::core::HSTRING::from(lnk.as_os_str());
            SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(w.as_ptr() as *const _), None);
        }
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

const KEEP_OLD_ICONS: usize = 40;

/// Saves the icon under a name that changes with its content, so Windows'
/// icon cache can't keep showing an old one. Removes older copies.
fn write_ico(icon: &egui::IconData) -> Option<std::path::PathBuf> {
    use image::codecs::ico::{IcoEncoder, IcoFrame};
    use std::hash::{Hash, Hasher};
    let img = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba.clone())?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    icon.rgba.hash(&mut hasher);
    let dir = uniloader_core::paths::data_dir().join("icons");
    std::fs::create_dir_all(&dir).ok()?;
    let name = format!("taskbar-{:016x}.ico", hasher.finish());
    let path = dir.join(&name);
    if !path.exists() {
        let mut frames = Vec::new();
        for size in [16u32, 24, 32, 48, 64, 256] {
            let s = image::imageops::resize(&img, size, size, image::imageops::FilterType::Lanczos3);
            frames.push(IcoFrame::as_png(s.as_raw(), size, size, image::ExtendedColorType::Rgba8).ok()?);
        }
        let file = std::fs::File::create(&path).ok()?;
        IcoEncoder::new(file).encode_images(&frames).ok()?;
    }
    // Explorer keeps using the icon file a pin was made with until it
    // rereads the shortcut, and shows a blank icon if that file is gone.
    // So old icons stay; only the oldest go once there are many.
    let mut old: Vec<_> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("taskbar-") && e.file_name() != name.as_str())
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    old.sort();
    let extra = old.len().saturating_sub(KEEP_OLD_ICONS);
    for (_, p) in old.into_iter().take(extra) {
        let _ = std::fs::remove_file(p);
    }
    Some(path)
}

unsafe fn window_props(hwnd: isize, exe: &std::path::Path, ico: &std::path::Path) -> windows::core::Result<()> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Storage::EnhancedStorage::*;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    let store: IPropertyStore = SHGetPropertyStoreForWindow(HWND(hwnd as *mut _))?;
    let exe = exe.display().to_string();
    store.SetValue(&PKEY_AppUserModel_ID, &wide(APP_ID)?)?;
    store.SetValue(&PKEY_AppUserModel_RelaunchCommand, &wide(&format!("\"{exe}\""))?)?;
    store.SetValue(&PKEY_AppUserModel_RelaunchDisplayNameResource, &wide("UniLoader")?)?;
    store.SetValue(&PKEY_AppUserModel_RelaunchIconResource, &wide(&format!("{},0", ico.display()))?)?;
    store.Commit()
}

/// Taskbar pins are shortcuts under "User Pinned": TaskBar for classic
/// pins, and ImplicitAppShortcuts\<id> for pins Windows 11 makes from the
/// window's app id (that's the one the taskbar actually uses for us). Point
/// UniLoader's at this exe and the new icon, so a pin made from an old or
/// deleted copy is repaired too.
unsafe fn repoint_pinned(exe: &std::path::Path, ico: &std::path::Path) -> Vec<std::path::PathBuf> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink, SLGP_RAWPATH};
    let mut changed = Vec::new();
    let Some(appdata) = std::env::var_os("APPDATA") else { return changed };
    let root = std::path::Path::new(&appdata).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned");
    // The Start menu shortcut shares the app id, so keep it in step too.
    let mut links = vec![std::path::Path::new(&appdata).join(r"Microsoft\Windows\Start Menu\Programs\UniLoader.lnk")];
    links.retain(|p| p.exists());
    let mut dirs = vec![(root, 0)];
    while let Some((dir, depth)) = dirs.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && depth < 2 {
                dirs.push((p, depth + 1));
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                links.push(p);
            }
        }
    }
    // A copy running from Temp (inside a zip) shouldn't become a pin's target.
    let exe_is_lasting = !uniloader_ui::install::running_from_temp();
    let same =
        |a: &std::path::Path, b: &std::path::Path| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());
    for path in links {
        let r: windows::core::Result<()> = (|| {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = link.cast()?;
            file.Load(&HSTRING::from(path.as_os_str()), STGM_READWRITE)?;
            let mut buf = [0u16; 1024];
            link.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let target = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len]));
            let store: IPropertyStore = link.cast()?;
            let id = store.GetValue(&PKEY_AppUserModel_ID).map(|v| v.to_string()).unwrap_or_default();
            if !(same(&target, exe) || id == APP_ID) {
                return Ok(());
            }
            let retarget = exe_is_lasting && !same(&target, exe);
            let mut cur = [0u16; 1024];
            let mut index = 0;
            if link.GetIconLocation(&mut cur, &mut index).is_ok() {
                let len = cur.iter().position(|&c| c == 0).unwrap_or(cur.len());
                if same(std::path::Path::new(&String::from_utf16_lossy(&cur[..len])), ico) && id == APP_ID && !retarget
                {
                    return Ok(());
                }
            }
            if retarget {
                link.SetPath(&HSTRING::from(exe.as_os_str()))?;
                if let Some(dir) = exe.parent() {
                    link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
                }
            }
            link.SetIconLocation(&HSTRING::from(ico.as_os_str()), 0)?;
            store.SetValue(&PKEY_AppUserModel_ID, &wide(APP_ID)?)?;
            store.Commit()?;
            file.Save(None, true)?;
            log(&format!("updated {} -> {}", path.display(), ico.display()));
            changed.push(path.clone());
            Ok(())
        })();
        match r {
            Ok(()) => {}
            Err(e) => log(&format!("couldn't update {}: {e}", path.display())),
        }
    }
    changed
}

/// A string property value of the type the shell expects (VT_LPWSTR).
unsafe fn wide(s: &str) -> windows::core::Result<windows::Win32::System::Com::StructuredStorage::PROPVARIANT> {
    use windows::Win32::System::Com::StructuredStorage::{PropVariantChangeType, PROPVARIANT, PROPVAR_CHANGE_FLAGS};
    let bstr = PROPVARIANT::from(s);
    let mut out = PROPVARIANT::default();
    PropVariantChangeType(&mut out, &bstr, PROPVAR_CHANGE_FLAGS(0), windows::Win32::System::Variant::VT_LPWSTR)?;
    Ok(out)
}

/// Notes on taskbar icon updates in %APPDATA%\UniLoader\taskbar.log, for
/// diagnosing pins that don't follow the chosen colors.
fn log(msg: &str) {
    use std::io::Write;
    let path = uniloader_core::paths::data_dir().join("taskbar.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 64 * 1024) {
        let _ = std::fs::remove_file(&path);
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{secs}] {msg}");
    }
}
