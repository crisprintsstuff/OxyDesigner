//! File menu behaviour: new/open/save, the unsaved-changes prompt, the
//! window title, and autosave with crash recovery.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui;
use oxy_doc::Document;
use oxy_doc::project::EXTENSION;

use crate::app::OxyApp;

pub(crate) const NEW: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::N);
pub(crate) const OPEN: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::O);
pub(crate) const SAVE: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::S);
pub(crate) const SAVE_AS: egui::KeyboardShortcut = egui::KeyboardShortcut::new(
    egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
    egui::Key::S,
);

/// How often unsaved changes are written to the recovery file.
pub const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(120);

/// An action that would discard unsaved changes, waiting for the user.
#[derive(Clone, Debug, PartialEq)]
pub enum PendingAction {
    New,
    /// Open; `None` shows the file dialog after confirming.
    Open(Option<PathBuf>),
    Quit,
}

/// File-related UI state, owned by [`OxyApp`].
#[derive(Debug)]
pub struct ProjectUi {
    pub embedded: bool,
    pub recovery: Option<PathBuf>,
    pub pending: Option<PendingAction>,
    /// A recovery file from a previous session, offered at startup.
    pub recovery_offer: Option<PathBuf>,
    pub(crate) allow_close: bool,
    last_autosave: Instant,
    last_title: String,
}

impl ProjectUi {
    pub fn new(embedded: bool) -> Self {
        let recovery = recovery_path(embedded);
        let recovery_offer = recovery.clone().filter(|p| p.exists());
        Self {
            embedded,
            recovery,
            pending: None,
            recovery_offer,
            allow_close: false,
            last_autosave: Instant::now(),
            last_title: String::new(),
        }
    }
}

/// Where autosave writes: `<local data dir>/OxyDesigner/recovery/autosave.oxy`.
pub fn recovery_path(embedded: bool) -> Option<PathBuf> {
    let name = if embedded {
        "OxyDesigner-Portal"
    } else {
        "OxyDesigner"
    };
    let dirs = directories::ProjectDirs::from("", "", name)?;
    Some(
        dirs.data_local_dir()
            .join("recovery")
            .join(format!("autosave.{EXTENSION}")),
    )
}

pub(crate) fn remove_recovery(files: &ProjectUi) {
    if files.recovery_offer.is_none()
        && let Some(p) = &files.recovery
    {
        let _ = std::fs::remove_file(p);
    }
}

fn with_extension(mut path: PathBuf) -> PathBuf {
    if path.extension().and_then(|e| e.to_str()) != Some(EXTENSION) {
        path.set_extension(EXTENSION);
    }
    path
}

impl OxyApp {
    /// Ask before an action that would lose unsaved changes.
    pub fn request(&mut self, action: PendingAction) {
        if self.doc.is_dirty() {
            self.files.pending = Some(action);
        } else {
            self.perform(action);
        }
    }

    fn perform(&mut self, action: PendingAction) {
        match action {
            PendingAction::New => {
                self.replace_document(Document::default());
                self.status = "New project".into();
            }
            PendingAction::Open(path) => {
                let path = path.or_else(|| {
                    rfd::FileDialog::new()
                        .set_title("Open project")
                        .add_filter("OxyDesigner project", &[EXTENSION])
                        .pick_file()
                });
                if let Some(path) = path {
                    self.open_project(&path);
                }
            }
            PendingAction::Quit => {
                self.files.allow_close = true;
                remove_recovery(&self.files);
                self.egui_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub fn open_project(&mut self, path: &Path) {
        match Document::open(path) {
            Ok(doc) => {
                self.replace_document(doc);
                self.status = format!("Opened {}", path.display());
            }
            Err(e) => {
                tracing::error!("failed to open {}: {e}", path.display());
                self.status = format!("Could not open {}: {e}", path.display());
            }
        }
    }

    pub(crate) fn replace_document(&mut self, mut doc: Document) {
        self.garment.replace_project(doc.take_snapshot());
        self.doc = doc;
        self.doc.drain_events();
        self.canvas_dirty = true;
        self.tools.cancel();
        self.tools.selected_seam = None;
        self.rename = None;
        self.mesh_preview.clear();
        self.frame_canvas_pending = true;
    }

    /// Save to the current file, or ask for one. Returns `true` on success.
    pub fn save(&mut self) -> bool {
        match self.doc.path().map(Path::to_owned) {
            Some(path) => self.save_to(&path),
            None => self.save_as(),
        }
    }

    pub fn save_as(&mut self) -> bool {
        let picked = rfd::FileDialog::new()
            .set_title("Save project")
            .add_filter("OxyDesigner project", &[EXTENSION])
            .set_file_name(format!("{}.{EXTENSION}", self.doc.title()))
            .save_file();
        match picked {
            Some(path) => self.save_to(&with_extension(path)),
            None => false,
        }
    }

    fn save_to(&mut self, path: &Path) -> bool {
        self.sync_canvas();
        let snapshot = self.garment.capture(self.doc.pattern());
        match self.doc.save_fitting(path, snapshot.as_ref()) {
            Ok(()) => {
                remove_recovery(&self.files);
                let detail = if snapshot.is_some() {
                    "with fitting"
                } else {
                    "from arrangement"
                };
                self.status = format!("Saved {} {detail}", path.display());
                true
            }
            Err(e) => {
                tracing::error!("failed to save {}: {e}", path.display());
                self.status = format!("Could not save: {e}");
                false
            }
        }
    }

    /// Per-frame housekeeping: shortcuts, close requests, title, autosave
    /// and the dialogs.
    pub fn project_ui(&mut self, ctx: &egui::Context) {
        let (new, open, save, save_as) = ctx.input_mut(|i| {
            let save_as = i.consume_shortcut(&SAVE_AS);
            (
                i.consume_shortcut(&NEW),
                i.consume_shortcut(&OPEN),
                i.consume_shortcut(&SAVE),
                save_as,
            )
        });
        if new {
            self.request(PendingAction::New);
        }
        if open {
            self.request(PendingAction::Open(None));
        }
        if save_as {
            self.save_as();
        } else if save {
            self.save();
        }

        // Closing the window with unsaved changes asks first.
        if !self.files.embedded
            && ctx.input(|i| i.viewport().close_requested())
            && !self.files.allow_close
        {
            if self.doc.is_dirty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.files.pending = Some(PendingAction::Quit);
            } else {
                remove_recovery(&self.files);
            }
        }

        let title = format!(
            "{}{} — OxyDesigner",
            self.doc.title(),
            if self.doc.is_dirty() { " •" } else { "" }
        );
        if title != self.files.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.files.last_title = title;
        }

        self.background();
        self.unsaved_changes_dialog(ctx);
        self.recovery_dialog(ctx);
    }

    pub(crate) fn background(&mut self) {
        if self.files.recovery_offer.is_none()
            && self.files.last_autosave.elapsed() >= AUTOSAVE_INTERVAL
        {
            self.files.last_autosave = Instant::now();
            self.autosave();
        }
    }

    fn autosave(&mut self) {
        let Some(path) = self.files.recovery.clone() else {
            return;
        };
        if !self.doc.is_dirty() {
            let _ = std::fs::remove_file(&path);
            return;
        }
        self.sync_canvas();
        let snapshot = self.garment.capture(self.doc.pattern());
        let result = std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))
            .map_err(oxy_doc::project::ProjectError::from)
            .and_then(|()| {
                oxy_doc::project::save_fitting(self.doc.pattern(), snapshot.as_ref(), &path)
            });
        if let Err(e) = result {
            tracing::warn!("autosave to {} failed: {e}", path.display());
        }
    }

    fn unsaved_changes_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.files.pending.clone() else {
            return;
        };
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("unsaved-changes")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.heading("Save changes?");
            ui.label(format!(
                "“{}” has unsaved changes. They will be lost if you don't save them.",
                self.doc.title()
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    choice = Some(0);
                }
                if ui.button("Don't save").clicked() {
                    choice = Some(1);
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    choice = Some(2);
                }
            });
        });
        match choice {
            Some(0) => {
                self.files.pending = None;
                if self.save() {
                    self.perform(action);
                }
            }
            Some(1) => {
                self.files.pending = None;
                self.perform(action);
            }
            Some(_) => self.files.pending = None,
            None => {}
        }
    }

    fn recovery_dialog(&mut self, ctx: &egui::Context) {
        let Some(path) = self.files.recovery_offer.clone() else {
            return;
        };
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("recovery")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading("Recover unsaved work?");
            ui.label("OxyDesigner did not close normally last time. An autosaved copy of your work is available.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Recover").clicked() {
                    choice = Some(true);
                }
                if ui.button("Discard").clicked() {
                    choice = Some(false);
                }
            });
        });
        match choice {
            Some(true) => {
                self.files.recovery_offer = None;
                match Document::recover(&path) {
                    Ok(doc) => {
                        self.replace_document(doc);
                        self.status = "Recovered autosaved work — save it to keep it".into();
                    }
                    Err(e) => self.status = format!("Could not recover: {e}"),
                }
                let _ = std::fs::remove_file(&path);
            }
            Some(false) => {
                self.files.recovery_offer = None;
                let _ = std::fs::remove_file(&path);
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_is_added_once() {
        assert_eq!(
            with_extension("a/shirt".into()),
            PathBuf::from("a/shirt.oxy")
        );
        assert_eq!(
            with_extension("shirt.oxy".into()),
            PathBuf::from("shirt.oxy")
        );
        assert_eq!(
            with_extension("shirt.txt".into()),
            PathBuf::from("shirt.oxy")
        );
    }

    #[test]
    fn recovery_path_is_in_a_recovery_dir() {
        if let Some(p) = recovery_path(false) {
            assert_ne!(Some(&p), recovery_path(true).as_ref());
            assert!(p.ends_with("recovery/autosave.oxy"), "{}", p.display());
        }
    }
}
