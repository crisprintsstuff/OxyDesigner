//! The native `.oxy` project file (`docs/FILE_FORMATS.md` §1).
//!
//! A `.oxy` file is a ZIP archive:
//!
//! ```text
//! manifest.json   format name and version, app version, units, entries
//! pattern.json    the Pattern and authored scene
//! ```
//!
//! Optional `sim/state.bin` holds the last compatible fitting. Readers
//! ignore entries they do not know, so newer minor versions still open.
//! A newer *major* version is refused. Older versions go through
//! [`migrate`] before deserialising.

use std::io::{Read, Seek, Write};
use std::path::Path;

use crate::snapshot::Snapshot;
use oxy_pattern::Pattern;
use serde::{Deserialize, Serialize};

/// Value of `manifest.format`; identifies an OxyDesigner project.
pub const FORMAT_NAME: &str = "oxydesigner-project";
/// Current format version written by this build.
pub const FORMAT_VERSION: FormatVersion = FormatVersion { major: 1, minor: 7 };
/// File extension, without the dot.
pub const EXTENSION: &str = "oxy";

const MANIFEST: &str = "manifest.json";
const STATE: &str = "sim/state.bin";
const PATTERN: &str = "pattern.json";
/// Refuse to inflate any single entry beyond this (guards against zip bombs).
pub(crate) const MAX_ENTRY_BYTES: u64 = 256 * 1024 * 1024;

/// `major.minor` file-format version. Minor bumps only add optional data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FormatVersion {
    pub major: u32,
    pub minor: u32,
}

impl std::fmt::Display for FormatVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// `manifest.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub format_version: FormatVersion,
    /// Version of the application that wrote the file.
    pub app_version: String,
    /// Length unit of all geometry. Always `"m"`.
    pub units: String,
    /// Archive entries this file contains, besides the manifest.
    pub entries: Vec<String>,
}

impl Manifest {
    fn current() -> Self {
        Self {
            format: FORMAT_NAME.into(),
            format_version: FORMAT_VERSION,
            app_version: env!("CARGO_PKG_VERSION").into(),
            units: "m".into(),
            entries: vec![PATTERN.into()],
        }
    }
}

/// Errors from reading or writing project files.
#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("pattern and embedded avatar exceed the 256 MiB project entry limit")]
    TooLarge,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("not an OxyDesigner project ({0})")]
    NotAProject(String),
    #[error(
        "the file uses format {found}, which is newer than this version supports ({FORMAT_VERSION}); update OxyDesigner"
    )]
    TooNew { found: FormatVersion },
    #[error("the project file is damaged: {0}")]
    Corrupt(String),
}

impl From<zip::result::ZipError> for ProjectError {
    fn from(e: zip::result::ZipError) -> Self {
        match e {
            zip::result::ZipError::Io(io) => Self::Io(io),
            other => Self::NotAProject(other.to_string()),
        }
    }
}

/// Write a project to any seekable writer.
pub fn write_project<W: Write + Seek>(pattern: &Pattern, writer: W) -> Result<(), ProjectError> {
    write_fitting(pattern, None, writer)
}

pub(crate) fn pattern_crc(pattern: &Pattern) -> Option<u32> {
    Some(crc32fast::hash(&pretty_json(pattern).ok()?))
}

/// Write an optional completed frame only when it still matches the project.
pub fn write_fitting<W: Write + Seek>(
    pattern: &Pattern,
    snapshot: Option<&Snapshot>,
    writer: W,
) -> Result<(), ProjectError> {
    let data = pretty_json(pattern)?;
    if data.len() as u64 > MAX_ENTRY_BYTES {
        return Err(ProjectError::TooLarge);
    }
    let mut manifest = Manifest::current();
    let snapshot = snapshot
        .filter(|s| s.0.len() as u64 <= MAX_ENTRY_BYTES && s.matches(crc32fast::hash(&data)));
    if snapshot.is_some() {
        manifest.entries.push(STATE.into());
    }
    let mut zip = zip::ZipWriter::new(writer);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        // Fixed timestamp: identical content gives an identical file.
        .last_modified_time(zip::DateTime::default());
    zip.start_file(MANIFEST, opts)?;
    zip.write_all(&pretty_json(&manifest)?)?;
    zip.start_file(PATTERN, opts)?;
    zip.write_all(&data)?;
    if let Some(s) = snapshot {
        zip.start_file(STATE, opts)?;
        zip.write_all(&s.0)?;
    }
    zip.finish()?;
    Ok(())
}

/// Read a project from any seekable reader. The pattern is migrated to the
/// current format and validated before it is returned.
pub fn read_project<R: Read + Seek>(reader: R) -> Result<Pattern, ProjectError> {
    Ok(read_fitting(reader)?.0)
}

/// Read authored data even if the optional snapshot is damaged. The caller
/// validates the cache against a fresh drape with `Snapshot::restore`.
pub fn read_fitting<R: Read + Seek>(
    reader: R,
) -> Result<(Pattern, Option<Snapshot>), ProjectError> {
    let mut zip = zip::ZipArchive::new(reader)?;
    let manifest_bytes = read_entry(&mut zip, MANIFEST)
        .map_err(|_| ProjectError::NotAProject("no manifest.json".into()))?;
    let manifest: serde_json::Value = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| ProjectError::NotAProject(format!("unreadable manifest: {e}")))?;
    if manifest.get("format").and_then(|f| f.as_str()) != Some(FORMAT_NAME) {
        return Err(ProjectError::NotAProject(
            "unknown format in manifest".into(),
        ));
    }
    let version: FormatVersion = manifest
        .get("format_version")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .ok_or_else(|| ProjectError::Corrupt("missing or invalid format_version".into()))?;
    if version.major > FORMAT_VERSION.major {
        return Err(ProjectError::TooNew { found: version });
    }

    let bytes = read_entry(&mut zip, PATTERN)?;
    let corrupt = |e| ProjectError::Corrupt(format!("pattern.json: {e}"));
    // Avoid building a second tree of JSON values for embedded avatar arrays.
    let pattern: Pattern = if version.major == FORMAT_VERSION.major {
        serde_json::from_slice(&bytes).map_err(corrupt)?
    } else {
        let json = serde_json::from_slice(&bytes).map_err(corrupt)?;
        serde_json::from_value(migrate(version, json)?).map_err(corrupt)?
    };
    oxy_pattern::lint::validate_structure(&pattern).map_err(ProjectError::Corrupt)?;
    drop(bytes);
    let snapshot = manifest["entries"]
        .as_array()
        .is_some_and(|entries| entries.iter().any(|e| e == STATE))
        .then(|| Snapshot(read_entry(&mut zip, STATE).unwrap_or_default()));
    Ok((pattern, snapshot))
}

/// Bring `pattern.json` from an older format version to the current one.
///
/// Each future major version adds a step here (`v1_to_v2`, …) with a test
/// that opens a file saved by the older version.
pub fn migrate(
    from: FormatVersion,
    pattern: serde_json::Value,
) -> Result<serde_json::Value, ProjectError> {
    match from.major {
        // 0.x was never released; 1.x is current.
        1 => Ok(pattern),
        other => Err(ProjectError::Corrupt(format!(
            "unsupported format major version {other}"
        ))),
    }
}

/// Save to a path atomically: write a temporary file next to it, then
/// rename it over the target, so a crash never leaves a half-written project.
pub fn save_to_path(pattern: &Pattern, path: &Path) -> Result<(), ProjectError> {
    save_fitting(pattern, None, path)
}

/// Save a fitting atomically, including for recovery copies.
pub fn save_fitting(
    pattern: &Pattern,
    snapshot: Option<&Snapshot>,
    path: &Path,
) -> Result<(), ProjectError> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.saving"));
    let result = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        write_fitting(pattern, snapshot, &mut file)?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

pub fn load_from_path(path: &Path) -> Result<Pattern, ProjectError> {
    read_project(std::io::BufReader::new(std::fs::File::open(path)?))
}

fn read_entry<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    name: &str,
) -> Result<Vec<u8>, ProjectError> {
    let entry = zip
        .by_name(name)
        .map_err(|_| ProjectError::Corrupt(format!("missing {name}")))?;
    let mut buf = Vec::new();
    entry.take(MAX_ENTRY_BYTES + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_ENTRY_BYTES {
        return Err(ProjectError::Corrupt(format!("{name} is too large")));
    }
    Ok(buf)
}

/// Pretty-printed JSON with a trailing newline (diff-friendly).
fn pretty_json<T: Serialize>(value: &T) -> Result<Vec<u8>, ProjectError> {
    let mut v =
        serde_json::to_vec_pretty(value).map_err(|e| ProjectError::Corrupt(e.to_string()))?;
    v.push(b'\n');
    Ok(v)
}
