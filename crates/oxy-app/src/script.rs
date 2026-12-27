use crate::app;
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
