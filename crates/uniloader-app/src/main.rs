#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod jobs;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("UniLoader")
            .with_inner_size([1100.0, 700.0])
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "UniLoader",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
