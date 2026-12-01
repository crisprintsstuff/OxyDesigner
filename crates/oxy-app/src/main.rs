//! OxyDesigner desktop application.
//!
//! The workspace shell (Pattern, Sewing, Fabric, Simulate) around a 3D
//! viewport and a 2D pattern canvas, `.oxy` projects, avatar import (menu,
//! drag and drop, or a path on the command line) and live cloth simulation.
//! See `docs/RENDERING_AND_UI.md`.
//!
//! Scripted options for screenshots and headless checks:
//! `--workspace pattern|sewing|fabric|simulate`, `--simulate`,
//! `--select-first`, `--select-seam`, `--mesh-preview`, `--frames N`,
//! `--screenshot out.png` (saved after N frames, then the app quits).

mod app;
mod canvas_tools;
mod garment;
mod inspector;
mod mesh_preview;
mod project_ui;
mod theme;
mod view_pane;

use std::path::PathBuf;

/// Options that put the app in a given state, for screenshots and tests.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    pub workspace: Option<app::Workspace>,
    pub simulate: bool,
    pub select_first: bool,
    pub select_seam: bool,
    pub mesh_preview: bool,
    /// Frames to run before taking the screenshot.
    pub frames: u32,
    pub screenshot: Option<PathBuf>,
}

/// Split arguments into the file to open and the scripted options.
fn parse_args(args: impl IntoIterator<Item = String>) -> Result<(Option<PathBuf>, Script), String> {
    let mut script = Script {
        frames: 30,
        ..Script::default()
    };
    let mut path = None;
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--workspace" => {
                let v = value("--workspace")?;
                script.workspace = Some(
                    app::Workspace::ALL
                        .into_iter()
                        .find(|w| w.label().eq_ignore_ascii_case(&v))
                        .ok_or(format!("unknown workspace `{v}`"))?,
                );
            }
            "--simulate" => script.simulate = true,
            "--select-first" => script.select_first = true,
            "--select-seam" => script.select_seam = true,
            "--mesh-preview" => script.mesh_preview = true,
            "--frames" => {
                let v = value("--frames")?;
                script.frames = v.parse().map_err(|_| format!("bad frame count `{v}`"))?;
            }
            "--screenshot" => script.screenshot = Some(value("--screenshot")?.into()),
            s if s.starts_with("--") => return Err(format!("unknown option `{s}`")),
            _ => path = Some(PathBuf::from(a)),
        }
    }
    Ok((path, script))
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,wgpu_core=warn,wgpu_hal=warn,naga=warn".into()),
        )
        .init();

    let (initial_path, script) =
        parse_args(std::env::args().skip(1)).map_err(|e| anyhow::anyhow!(e))?;
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("OxyDesigner")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([800.0, 500.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "OxyDesigner",
        options,
        Box::new(move |cc| {
            let mut app = app::OxyApp::new(cc, initial_path)?;
            app.set_script(script);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("failed to start the application: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn parses_scripted_options() {
        let (path, s) = parse_args(args(
            "shirt.oxy --workspace sewing --simulate --frames 90 --screenshot a.png",
        ))
        .unwrap();
        assert_eq!(path, Some(PathBuf::from("shirt.oxy")));
        assert_eq!(s.workspace, Some(app::Workspace::Sewing));
        assert!(s.simulate);
        assert_eq!(s.frames, 90);
        assert_eq!(s.screenshot, Some(PathBuf::from("a.png")));
    }

    #[test]
    fn rejects_bad_options() {
        assert!(parse_args(args("--workspace nowhere")).is_err());
        assert!(parse_args(args("--frames")).is_err());
        assert!(parse_args(args("--bogus")).is_err());
    }
}
