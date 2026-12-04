//! Daedalus Learn: programming tasks in many languages, checked on your own
//! computer, with a skills memory that remembers what you know and where you
//! stumble, and turns it into a compact profile.

// Release builds on Windows: no console window behind the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod view;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Daedalus Learn")
            .with_app_id("dev.daedalus.Learn")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../../DaedalusRust/packaging/icons/daedalus-256.png"
                ))
                .unwrap_or_default(),
            )
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Daedalus Learn",
        options,
        Box::new(|cc| Ok(Box::new(app::LearnApp::new(&cc.egui_ctx)))),
    )
}
