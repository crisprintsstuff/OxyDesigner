//! OxyDesigner desktop application.
//!
//! The workspace shell (Pattern, Sewing, Fabric, Simulate) around a 3D
//! viewport and a 2D pattern canvas, `.oxy` projects, avatar import (menu,
//! drag and drop, or a path on the command line) and live cloth simulation.
//! See `docs/RENDERING_AND_UI.md`.
//!
//! Scripted options for screenshots and headless checks:
//! `--workspace pattern|sewing|fabric|simulate`, `--simulate`,
//! `--sample NAME`, `--select-first`, `--select NAME`, `--select-seam`, `--mesh-preview`, `--frames N`,
//! `--screenshot out.png` (saved after N frames, then the app quits).
//! `--version` and `--help` print and exit without opening a window (release
//! checks run them on machines without a GPU).

mod app;
mod canvas_tools;
mod drafting;
mod garment;
mod inspector;
mod joints;
mod mesh_preview;
mod notches;
mod project_ui;
mod sewing;
mod theme;
mod view_pane;

use std::path::PathBuf;

/// Options that put the app in a given state, for screenshots and tests.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    pub workspace: Option<app::Workspace>,
    pub simulate: bool,
    pub select_first: bool,
    /// Select the piece with this name.
    pub select: Option<String>,
    pub select_seam: bool,
    pub mesh_preview: bool,
    /// Starter garment to open instead of the default (`oxy_doc::sample::NAMES`).
    pub sample: Option<String>,
    /// Frames to run before taking the screenshot.
    pub frames: u32,
    pub screenshot: Option<PathBuf>,
}

const HELP: &str = "\
oxydesigner [FILE] [OPTIONS]

FILE                 a project (.oxy) or an avatar mesh (.obj, .gltf, .glb)

Options:
  --workspace NAME   pattern, sewing, fabric or simulate
  --simulate         start the cloth simulation
  --select-first     select the first piece
  --select NAME      select the piece called NAME
  --select-seam      select the first seam
  --mesh-preview     show the simulation mesh
  --sample NAME      start with a starter garment: t-shirt (default) or tank-top
  --frames N         frames to run before --screenshot (default 30)
  --screenshot PNG   save a screenshot after N frames, then quit
  --version          print the version and exit
  --help             print this help and exit
";

/// What the command line asks for.
#[derive(Debug, PartialEq)]
enum Run {
    App(Option<PathBuf>, Script),
    Print(String),
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Run, String> {
    let args: Vec<String> = args.into_iter().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        return Ok(Run::Print(format!(
            "OxyDesigner {}",
            env!("CARGO_PKG_VERSION")
        )));
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        return Ok(Run::Print(HELP.trim_end().to_owned()));
    }
    let (path, script) = parse_args(args)?;
    Ok(Run::App(path, script))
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
            "--select" => script.select = Some(value("--select")?),
            "--select-seam" => script.select_seam = true,
            "--mesh-preview" => script.mesh_preview = true,
            "--sample" => {
                let v = value("--sample")?;
                if !oxy_doc::sample::NAMES.contains(&v.as_str()) {
                    return Err(format!("unknown sample `{v}`"));
                }
                script.sample = Some(v);
            }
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

/// The app icon, drawn by `tools/release/make_icon.py`.
fn window_icon() -> eframe::egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../../../tools/release/oxydesigner.png"))
        .expect("the bundled icon is a valid PNG")
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,wgpu_core=warn,wgpu_hal=warn,naga=warn".into()),
        )
        .init();

    let (initial_path, script) =
        match parse(std::env::args().skip(1)).map_err(|e| anyhow::anyhow!("{e}\n\n{HELP}"))? {
            Run::App(path, script) => (path, script),
            Run::Print(text) => {
                println!("{text}");
                return Ok(());
            }
        };
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("OxyDesigner")
            .with_icon(window_icon())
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
        let (_, s) = parse_args(args("--sample tank-top")).unwrap();
        assert_eq!(s.sample.as_deref(), Some("tank-top"));
        assert!(parse_args(args("--sample gown")).is_err());
    }

    #[test]
    fn version_and_help_print_without_a_window() {
        assert_eq!(
            parse(args("--frames 3 --version")).unwrap(),
            Run::Print(format!("OxyDesigner {}", env!("CARGO_PKG_VERSION")))
        );
        let Run::Print(help) = parse(args("--help")).unwrap() else {
            panic!("help should print");
        };
        assert!(help.contains("--screenshot"));
        assert!(matches!(
            parse(args("a.oxy")).unwrap(),
            Run::App(Some(_), _)
        ));
    }

    #[test]
    fn rejects_bad_options() {
        assert!(parse_args(args("--workspace nowhere")).is_err());
        assert!(parse_args(args("--frames")).is_err());
        assert!(parse_args(args("--bogus")).is_err());
    }
}
