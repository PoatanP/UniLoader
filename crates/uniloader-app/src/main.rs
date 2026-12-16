#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use uniloader_ui::app::App;

#[cfg(windows)]
mod sign_in_window;

struct Native(App);

impl eframe::App for Native {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.draw(ui);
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
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("UniLoader")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([820.0, 520.0])
            .with_app_id("UniLoader")
            .with_icon(startup_icon()),
        ..Default::default()
    };
    eframe::run_native("UniLoader", options, Box::new(|cc| Ok(Box::new(Native(App::new(&cc.egui_ctx))))))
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
