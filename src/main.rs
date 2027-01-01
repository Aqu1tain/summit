use summit::app::CelesteMapEditor;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    eframe::run_native(
        "Summit",
        eframe::NativeOptions::default(),
        Box::new(|cc| Box::new(CelesteMapEditor::new(cc))),
    );
}
