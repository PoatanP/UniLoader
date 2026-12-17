#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use uniloader_ui::app::App;

#[cfg(windows)]
mod sign_in_window;
#[cfg(windows)]
mod taskbar_icon;

struct Native {
    app: App,
    /// Which window icon the taskbar shows (see `App::window_icon`).
    #[cfg_attr(not(windows), allow(dead_code))]
    icon_shown: u64,
    /// Icon waiting to go to pins and shortcuts, and since when. Waiting
    /// until the colors stop changing avoids rewriting shortcuts and icon
    /// files on every frame of a color-wheel drag.
    #[cfg_attr(not(windows), allow(dead_code))]
    shell_pending: Option<(u64, std::time::Instant)>,
    #[cfg_attr(not(windows), allow(dead_code))]
    shell_shown: u64,
}

impl eframe::App for Native {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.app.draw(ui);
        // egui only sets the window's small icon (title bar). The taskbar
        // and Alt+Tab use the big one, which otherwise stays the .exe's.
        #[cfg(windows)]
        if let Some((generation, icon)) = self.app.window_icon() {
            if generation != self.icon_shown {
                taskbar_icon::set(frame, &icon);
                self.icon_shown = generation;
                self.shell_pending = Some((generation, std::time::Instant::now()));
            }
            if let Some((g, since)) = self.shell_pending {
                // The first icon goes out at once; later ones once settled.
                let settle = if self.shell_shown == 0 { 0 } else { 800 };
                if g == generation && since.elapsed().as_millis() >= settle {
                    taskbar_icon::set_shell_icon(frame, &icon);
                    self.shell_shown = g;
                    self.shell_pending = None;
                } else {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                }
            }
        }
        #[cfg(not(windows))]
        let _ = frame;
    }
}

fn main() -> eframe::Result {
    // `uniloader --sign-in URL REDIRECT`: the Microsoft sign-in window,
    // started by the app itself.
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 4 && args[1] == "--sign-in" {
        #[cfg(windows)]
        sign_in_window::run(&args[2], &args[3]);
        #[cfg(not(windows))]
        std::process::exit(3);
    }
    #[cfg(windows)]
    taskbar_icon::set_process_app_id();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("UniLoader")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([820.0, 520.0])
            .with_app_id("PoatanP.UniLoader")
            .with_icon(startup_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "UniLoader",
        options,
        Box::new(|cc| {
            Ok(Box::new(Native { app: App::new(&cc.egui_ctx), icon_shown: 0, shell_pending: None, shell_shown: 0 }))
        }),
    )
}

/// The window icon from the first frame on, in the logo and colors the
/// user picked (the app keeps it in sync after that). Without this the
/// taskbar briefly shows eframe's default icon.
fn startup_icon() -> egui::IconData {
    let prefs = uniloader_core::instance::Library::open_default().map(|l| l.prefs).unwrap_or_default();
    let brand = uniloader_ui::theme::palette_for(prefs.theme).brand;
    let accent = prefs.accent.map_or(brand, |[r, g, b]| egui::Color32::from_rgb(r, g, b));
    let img = uniloader_ui::logo::image(prefs.logo, prefs.custom_logo.as_deref(), accent, prefs.logo_colors);
    let img = image::imageops::resize(&img, 256, 256, image::imageops::FilterType::Lanczos3);
    egui::IconData { rgba: img.into_raw(), width: 256, height: 256 }
}
