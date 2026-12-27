//! OxyPortal v1 stdio entry point. The desktop and worker use the same editor.
#![forbid(unsafe_code)]

mod app;
mod canvas_tools;
mod drafting;
mod garment;
mod inspector;
mod joints;
mod mesh_preview;
mod notches;
mod project_ui;
mod script;
mod sewing;
mod theme;
mod view_pane;

pub use script::Script;

pub use app::OxyApp;
use app::Workspace;
use eframe::egui;
use egui_wgpu::wgpu;
use portal_wire::{API, Request, receive, send, write_frame};
use rfd::MessageDialogResult;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use view_pane::RenderState;

const VERSION: &str = env!("OXYDESIGNER_VERSION");

#[derive(Debug)]
struct DropPath(PathBuf);

impl egui::DroppedFile for DropPath {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

fn renderer(limit: usize, gpu: bool) -> anyhow::Result<RenderState> {
    anyhow::ensure!(limit > 0, "invalid texture limit");
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: if gpu {
            wgpu::PowerPreference::HighPerformance
        } else {
            wgpu::PowerPreference::LowPower
        },
        ..Default::default()
    }))?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
    Ok(RenderState {
        limit: limit.min(device.limits().max_texture_dimension_2d as usize) as u32,
        adapter,
        device,
        queue,
        native: None,
    })
}

fn approve_close(app: &mut OxyApp, prompt: impl FnOnce() -> MessageDialogResult) -> bool {
    if app.doc.is_dirty() {
        match prompt() {
            MessageDialogResult::Yes => return app.save(),
            MessageDialogResult::No => {}
            _ => return false,
        }
    }
    project_ui::remove_recovery(&app.files);
    true
}

fn prompt() -> MessageDialogResult {
    rfd::MessageDialog::new()
        .set_title("Close OxyDesigner")
        .set_description("Save changes before closing? Choose No to discard your changes.")
        .set_buttons(rfd::MessageButtons::YesNoCancel)
        .show()
}

fn preferences(path: &Path, workspace: Workspace) -> io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path)?;
    file.write_all(workspace.label().as_bytes())?;
    file.persist(path.join("workspace"))?;
    Ok(())
}

fn main() -> anyhow::Result<()> {
    if std::env::args_os().nth(1).as_deref() == Some("--version".as_ref()) {
        println!("OxyDesigner {VERSION} portal-{API}");
        return Ok(());
    }
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .with_writer(io::stderr)
        .init();
    let mut reader = BufReader::new(io::stdin().lock());
    let mut writer = BufWriter::with_capacity(128 * 1024, io::stdout().lock());
    let Request::Start { limit, gpu, files } = receive(&mut reader)? else {
        anyhow::bail!("expected Start");
    };
    let root = directories::ProjectDirs::from("", "", "OxyDesigner-Portal")
        .ok_or_else(|| io::Error::other("missing preferences directory"))?;
    let dir = root.config_dir();
    std::fs::create_dir_all(dir)?;
    let rs = renderer(limit, gpu)?;
    let ctx = egui::Context::default();
    // Like desktop file drops, this single-document editor opens the last path.
    let mut app = OxyApp::from_renderer(&ctx, &rs, files.into_iter().next_back())?;
    if let Ok(name) = std::fs::read_to_string(dir.join("workspace"))
        && let Some(w) = Workspace::ALL.into_iter().find(|w| w.label() == name)
    {
        app.set_workspace(w);
    }
    send(&mut writer, &(API, VERSION))?;
    loop {
        match receive(&mut reader)? {
            Request::Start { .. } => anyhow::bail!("already started"),
            Request::Paint(mut input, paths) => {
                input.max_texture_side = Some(rs.limit as usize);
                input.dropped_files = paths
                    .into_iter()
                    .map(|p| Arc::new(DropPath(p)) as egui::DroppedFileHandle)
                    .collect();
                let output = ctx.run_ui(*input, |ui| app.draw(ui, &rs));
                write_frame(&mut writer, &ctx, output)?;
            }
            Request::Idle => {
                app.background();
                send(&mut writer, &true)?;
            }
            request @ (Request::Save | Request::Close) => {
                let close = matches!(request, Request::Close);
                let approved = !close || approve_close(&mut app, prompt);
                if let Err(e) = preferences(dir, app.workspace) {
                    eprintln!("OxyDesigner preferences: {e}");
                }
                send(&mut writer, &approved)?;
                if close && approved {
                    return Ok(());
                }
            }
        }
    }
}

#[cfg(test)]
mod portal_tests {
    use super::*;

    #[test]
    fn edit_cancel_save_reopen() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("draft.oxy");
        oxy_doc::sample::t_shirt().save_as(&path)?;
        let ctx = egui::Context::default();
        let rs = renderer(4096, false)?;
        let mut app = OxyApp::from_renderer(&ctx, &rs, Some(path.clone()))?;
        app.files.recovery = None;
        let id = app.doc.pattern().pieces().next().expect("sample piece").0;
        let edit = oxy_doc::PatternCommand::RenamePiece(id, "Bodice".into());
        app.doc.execute(&edit)?;
        assert!(!approve_close(&mut app, || MessageDialogResult::Cancel));
        assert!(app.doc.is_dirty());
        assert!(approve_close(&mut app, || MessageDialogResult::Yes));
        assert!(!app.doc.is_dirty());
        let saved = oxy_doc::Document::open(&path)?;
        assert_eq!(
            saved.pattern().piece(id).expect("saved piece").name,
            "Bodice"
        );
        Ok(())
    }
}
