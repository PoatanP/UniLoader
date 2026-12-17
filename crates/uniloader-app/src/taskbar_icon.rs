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
