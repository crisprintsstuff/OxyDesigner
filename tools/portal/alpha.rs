//! Exercise OxyPortal's actual installer offline against an approved local file.
//! Only the test catalog is injected. The host checkout stays read-only.
#![allow(dead_code)]
#![forbid(unsafe_code)]

#[path = "../../target/portal-alpha/crates/oxyportal/src/catalog.rs"]
mod catalog;
#[path = "../../target/portal-alpha/crates/oxyportal/src/github.rs"]
mod github;
#[path = "../../target/portal-alpha/crates/oxyportal/src/packages.rs"]
mod packages;

use eframe::egui::{self, Mesh, Rect, TextureId, epaint::ImageDelta};
use packages::{Candidate, Installed, Result};
use portal_wire::{API, Renderer, Request, read_frame, receive, send};
use std::io::{self, BufReader};
use std::process::Stdio;

const VERSION: &str = "0.0.1-alpha.1";

#[derive(Default)]
struct Frame {
    textures: std::collections::HashSet<TextureId>,
    draws: usize,
}

impl Renderer for Frame {
    fn upload(&mut self, id: TextureId, _: ImageDelta) -> io::Result<()> {
        self.textures.insert(id);
        Ok(())
    }

    fn draw(&mut self, _: Rect, mesh: Mesh) -> io::Result<()> {
        assert!(self.textures.contains(&mesh.texture_id));
        self.draws += 1;
        Ok(())
    }

    fn free(&mut self, id: TextureId) {
        self.textures.remove(&id);
    }
}

fn main() -> Result<()> {
    let tool: catalog::Tool = serde_json::from_str(include_str!("tool.json"))?;
    let root = tempfile::tempdir()?;
    let dir = root.path();
    let mut installed = Installed::read(dir)?;
    let archive = std::env::args_os().nth(1).ok_or("missing package")?;
    let candidate = Candidate::read(dir, std::fs::File::open(&archive)?, &[tool])?;
    candidate.probe()?;
    let filename = std::path::Path::new(&archive)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("bad path")?;
    assert_eq!(candidate.tool.asset(&candidate.package.version), filename);
    candidate.file.persist(candidate.package.path(dir)?)?;
    installed.switch(dir, Some(candidate.package))?;

    let package = Installed::read(dir)?.current.ok_or("missing install")?;
    let mut child = packages::command(&package.verified(dir)?)
        .env("XDG_CONFIG_HOME", dir)
        .env("XDG_DATA_HOME", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().ok_or("stdin")?;
    let mut output = BufReader::new(child.stdout.take().ok_or("stdout")?);
    send(
        &mut input,
        &Request::Start {
            limit: 4096,
            gpu: false,
            files: vec![],
        },
    )?;
    let hello: (String, String) = receive(&mut output)?;
    assert_eq!(hello, (API.into(), package.version.to_string()));
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280., 800.),
        )),
        ..Default::default()
    };
    send(&mut input, &Request::Paint(Box::new(raw), vec![]))?;
    let mut frame = Frame::default();
    let _ = read_frame(&mut output, &mut frame)?;
    assert!(frame.draws > 0 && frame.textures.len() >= 3);
    for request in [Request::Idle, Request::Save, Request::Close] {
        send(&mut input, &request)?;
        assert!(receive::<bool>(&mut output)?);
    }
    assert!(child.wait()?.success());
    Ok(())
}
