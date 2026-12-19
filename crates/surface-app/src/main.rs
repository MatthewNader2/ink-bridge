#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod config;
mod gestures;
mod icons;
mod ui;
mod win_stylus;

use app::SurfaceApp;
use eframe::egui;
use tracing_subscriber::EnvFilter;

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Ink Bridge — Stylus Canvas")
            .with_inner_size([1180.0, 760.0])
            .with_icon(std::sync::Arc::new(egui::IconData {
                rgba: include_bytes!("../../../assets/icon_64.rgba").to_vec(),
                width: 64,
                height: 64,
            })),
        ..Default::default()
    };

    eframe::run_native(
        "Ink Bridge",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            Ok(Box::new(SurfaceApp::new()))
        }),
    )
}
