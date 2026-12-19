mod app;
mod config;

use app::SurfaceApp;
use tracing_subscriber::EnvFilter;

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Ink Bridge — Stylus Canvas")
            .with_inner_size([1120.0, 740.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Ink Bridge",
        options,
        Box::new(|_cc| Ok(Box::new(SurfaceApp::new()))),
    )
}
