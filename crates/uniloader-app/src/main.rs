#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use uniloader_ui::app::App;

struct Native(App);

impl eframe::App for Native {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.draw(ui);
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("UniLoader")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([820.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native("UniLoader", options, Box::new(|cc| Ok(Box::new(Native(App::new(&cc.egui_ctx))))))
}
