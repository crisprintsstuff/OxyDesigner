//! OxyDesigner desktop application.
//!
//! Phase 0 shell: a window with a 3D viewport and a 2D pattern canvas side by
//! side, `.oxy` projects and mesh import (menu, drag and drop, or a path on
//! the command line) and camera navigation. See `docs/RENDERING_AND_UI.md`.

mod app;
mod canvas_tools;
mod mesh_preview;
mod project_ui;
mod sample;
mod view_pane;

use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,wgpu_core=warn,wgpu_hal=warn,naga=warn".into()),
        )
        .init();

    let initial_path = std::env::args_os().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("OxyDesigner")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([640.0, 400.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "OxyDesigner",
        options,
        Box::new(move |cc| Ok(Box::new(app::OxyApp::new(cc, initial_path)?))),
    )
    .map_err(|e| anyhow::anyhow!("failed to start the application: {e}"))
}
