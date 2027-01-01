use eframe::egui::vec2;
use summit::app::{Action, CelesteMapEditor};

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    eframe::run_native(
        "Summit",
        eframe::NativeOptions {
            drag_and_drop_support: true,
            initial_window_size: Some(vec2(1280.0, 800.0)),
            ..Default::default()
        },
        Box::new(|cc| {
            let mut editor = CelesteMapEditor::new(cc);
            if let Some(map) = std::env::args_os().nth(1) {
                editor.request(Action::Open(map.into()));
            }
            Box::new(editor)
        }),
    );
}
