// Without it, Windows opens a terminal next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::vec2;
use summit::app::{Action, CelesteMapEditor};
use summit::data::assets::config_dir;

/// An error that stops the program is written next to the settings, as apps have no terminal.
fn keep_last_error() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |error| {
        usual(error);
        let trace = std::backtrace::Backtrace::force_capture();
        let report = format!("Summit {}\n{error}\n{trace}\n", env!("CARGO_PKG_VERSION"));
        if let Some(folder) = config_dir() {
            let _ = std::fs::write(folder.join("last-error.txt"), report);
        }
    }));
}

fn main() {
    keep_last_error();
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
