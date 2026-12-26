//! Headless OxyDesigner command-line tool (P2.8, started).
//!
//! ```text
//! oxy-cli drape <project.oxy | --sample[=NAME]> [--avatar MESH] [--seconds S]
//!               [--export OUT.glb | OUT.obj] [--no-self-collision]
//! oxy-cli --version | --help
//! ```
//!
//! `drape` builds the cloth from the project's pieces, arrangement, fabrics
//! and seams, simulates it on the saved body or placeholder (unless
//! `--avatar` is given), prints one line of metrics and optionally exports the
//! result as glTF binary or OBJ + MTL. It is deterministic: the same inputs give the same
//! output.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, bail};
use oxy_collision::TriangleBvh;
use oxy_doc::{Document, PatternCommand, drape};
use oxy_math::Vec3;

const HELP: &str = "\
oxy-cli drape <project.oxy | --sample> [options]

Simulate a project's garment on an avatar and print metrics.

Options:
  --sample[=NAME]      use a starter garment instead of a project:
                       tank-top (default) or t-shirt
  --avatar MESH        avatar mesh (.obj, .gltf, .glb); default: project body or
                       placeholder. The garment moves onto the new body.
  --no-fit             with --avatar: leave the pieces where the project has them
  --seconds S          simulated time (default 4)
  --export OUT         write the draped garment: OUT.glb (glTF) or OUT.obj (+ .mtl)
  --no-self-collision  disable cloth–cloth collision
  --version            print the version
  --help               print this help
";

#[derive(Debug, Default, PartialEq)]
struct DrapeArgs {
    project: Option<PathBuf>,
    /// Starter garment name, when no project is given.
    sample: Option<String>,
    avatar: Option<PathBuf>,
    /// Move the garment onto `avatar`.
    fit: bool,
    seconds: f32,
    export: Option<PathBuf>,
    self_collision: bool,
}

#[derive(Debug, PartialEq)]
enum Cmd {
    Print(String),
    Drape(DrapeArgs),
}

fn parse(args: &[String]) -> anyhow::Result<Cmd> {
    if args.iter().any(|a| a == "--version" || a == "-V") {
        return Ok(Cmd::Print(format!("oxy-cli {}", env!("CARGO_PKG_VERSION"))));
    }
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        return Ok(Cmd::Print(HELP.trim_end().to_owned()));
    }
    let mut it = args.iter();
    match it.next().map(String::as_str) {
        Some("drape") => {}
        Some(other) => bail!("unknown command `{other}`\n\n{HELP}"),
        None => unreachable!("checked above"),
    }
    let mut d = DrapeArgs {
        seconds: 4.0,
        self_collision: true,
        fit: true,
        ..DrapeArgs::default()
    };
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().with_context(|| format!("{name} needs a value"));
        match a.as_str() {
            "--sample" => d.sample = Some("tank-top".into()),
            s if s.starts_with("--sample=") => {
                let name = &s["--sample=".len()..];
                if !oxy_doc::sample::NAMES.contains(&name) {
                    bail!(
                        "unknown sample `{name}` (expected one of {:?})",
                        oxy_doc::sample::NAMES
                    );
                }
                d.sample = Some(name.to_owned());
            }
            "--avatar" => d.avatar = Some(value("--avatar")?.into()),
            "--seconds" => {
                let v = value("--seconds")?;
                d.seconds = v.parse().with_context(|| format!("bad duration `{v}`"))?;
                if !(d.seconds > 0.0 && d.seconds <= 600.0) {
                    bail!("--seconds must be in (0, 600]");
                }
            }
            "--export" => d.export = Some(value("--export")?.into()),
            "--no-fit" => d.fit = false,
            "--no-self-collision" => d.self_collision = false,
            s if s.starts_with("--") => bail!("unknown option `{s}`"),
            _ if d.project.is_none() => d.project = Some(a.into()),
            _ => bail!("only one project can be given"),
        }
    }
    if d.sample.is_some() == d.project.is_some() {
        bail!("give either a project file or --sample");
    }
    Ok(Cmd::Drape(d))
}

fn project_settings(doc: &Document, args: &DrapeArgs) -> oxy_sim::SimSettings {
    let mut settings = drape::settings(doc.pattern());
    settings.self_collision &= args.self_collision;
    settings
}

/// Particles more than a millimetre inside the body, and the deepest one in
/// metres. Looks for skin within 5 cm.
fn below_skin(body: &TriangleBvh, particles: &[Vec3]) -> (usize, f32) {
    particles
        .iter()
        .filter_map(|p| Some(-body.closest_point(*p, 0.05)?.signed_distance(*p)))
        .filter(|depth| *depth > 0.001)
        .fold((0, 0.0), |(n, deepest), d| (n + 1, d.max(deepest)))
}

/// Run a drape and return the metrics line.
fn run_drape(a: &DrapeArgs) -> anyhow::Result<String> {
    let mut doc = match &a.project {
        Some(p) => Document::open(p).with_context(|| format!("opening {}", p.display()))?,
        None => {
            let name = a.sample.as_deref().unwrap_or("tank-top");
            oxy_doc::sample::by_name(name).with_context(|| format!("unknown sample `{name}`"))?
        }
    };
    if let Some(path) = &a.avatar {
        let p =
            oxy_io::import_avatar(path).with_context(|| format!("importing {}", path.display()))?;
        for note in p.corrections.notes() {
            eprintln!("Avatar {note}.");
        }
        let avatar = Some(std::sync::Arc::new(oxy_pattern::Avatar {
            name: path.display().to_string(),
            positions: p.mesh.positions.into(),
            triangles: p.mesh.triangles.into(),
            landmarks: p.landmarks,
        }));
        doc.execute(&if a.fit {
            PatternCommand::FitAvatar(avatar)
        } else {
            PatternCommand::SetAvatar(avatar)
        })?;
    }
    let avatar = match &doc.pattern().scene().avatar {
        Some(body) => {
            oxy_mesh::TriMesh::from_positions(body.positions.to_vec(), body.triangles.to_vec())?
        }
        None => oxy_mesh::primitives::placeholder_figure(),
    };
    let body = TriangleBvh::new(&avatar.positions, &avatar.triangles);
    let settings = project_settings(&doc, a);
    let mut d = drape::build(
        doc.pattern(),
        settings,
        Some(body.clone()),
        &BTreeMap::new(),
    );
    if a.avatar.is_none()
        && a.self_collision
        && let Some(snapshot) = doc.take_snapshot()
        && !snapshot.restore(doc.pattern(), &mut d)
    {
        eprintln!("Saved fitting unavailable. Starting from arrangement.");
    }
    if d.pieces.is_empty() {
        bail!("the pattern has no visible pieces that could be meshed");
    }
    let steps = (a.seconds * 60.0).round().max(1.0) as u32;
    let start = std::time::Instant::now();
    let mut stats = Default::default();
    for _ in 0..steps {
        stats = d.world.step(1.0 / 60.0);
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(steps);
    if let Some(out) = &a.export {
        oxy_io::export_garment(out, &d.export_pieces(doc.pattern()))
            .with_context(|| format!("writing {}", out.display()))?;
    }
    let p = d.world.positions();
    let lowest = p.iter().map(|v| v.y).fold(f32::INFINITY, f32::min);
    let highest = p.iter().map(|v| v.y).fold(f32::NEG_INFINITY, f32::max);
    let (inside, depth) = below_skin(&body, p);
    Ok(format!(
        "pieces {} · particles {} · seam links {} · simulated {:.1} s · widest seam gap {:.2} mm · \
         height {lowest:.3}..{highest:.3} m · body contacts {} · \
         below the skin {inside} (deepest {:.1} mm) · cloth contacts {} · {ms:.1} ms/step{}{}",
        d.pieces.len(),
        d.world.particle_count(),
        d.world.seam_link_count(),
        d.world.time(),
        stats.max_seam_gap * 1000.0,
        stats.contacts,
        depth * 1000.0,
        stats.self_contacts,
        if d.skipped.is_empty() {
            String::new()
        } else {
            format!(" · {} pieces not meshed", d.skipped.len())
        },
        if stats.rolled_back {
            " · UNSTABLE (rolled back)"
        } else {
            ""
        },
    ))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = parse(&args).and_then(|cmd| match cmd {
        Cmd::Print(text) => Ok(text),
        Cmd::Drape(d) => run_drape(&d),
    });
    match result {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("oxy-cli: {e:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn parses_drape_options() {
        let Cmd::Drape(d) = parse(&args(
            "drape shirt.oxy --seconds 2 --export o.obj --no-self-collision",
        ))
        .unwrap() else {
            panic!("expected drape");
        };
        assert_eq!(d.project, Some(PathBuf::from("shirt.oxy")));
        assert_eq!(d.seconds, 2.0);
        assert_eq!(d.export, Some(PathBuf::from("o.obj")));
        assert!(!d.self_collision && d.fit);
        let Cmd::Drape(d) = parse(&args("drape a.oxy --avatar b.glb --no-fit")).unwrap() else {
            panic!("expected drape");
        };
        assert!(!d.fit && d.avatar.is_some());
    }

    #[test]
    fn counts_particles_below_the_skin() {
        let cube = oxy_mesh::primitives::cuboid(Vec3::splat(0.1));
        let body = TriangleBvh::new(&cube.positions, &cube.triangles);
        let at = |x| Vec3::new(x, 0.0, 0.0);
        let (n, depth) = below_skin(&body, &[at(0.12), at(0.0995), at(0.09), at(0.07)]);
        assert_eq!(n, 2);
        assert!((depth - 0.03).abs() < 1e-5);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse(&args("drape")).is_err());
        assert!(parse(&args("drape a.oxy --sample")).is_err());
        assert!(parse(&args("drape --sample --seconds -1")).is_err());
        assert!(parse(&args("frobnicate")).is_err());
        assert!(parse(&args("drape --sample=gown")).is_err());
        let Cmd::Drape(d) = parse(&args("drape --sample=t-shirt")).unwrap() else {
            panic!("expected drape");
        };
        assert_eq!(d.sample.as_deref(), Some("t-shirt"));
        assert!(matches!(parse(&args("--version")).unwrap(), Cmd::Print(_)));
    }

    #[test]
    fn cli_respects_project_controls_and_explicit_override() {
        let mut doc = oxy_doc::sample::tank_top();
        let mut controls = doc.pattern().scene().simulation;
        controls.substeps = 16;
        for enabled in [true, false] {
            controls.self_collision = enabled;
            doc.execute(&oxy_doc::PatternCommand::SetSimulation(controls))
                .unwrap();
            for flag in ["", "--no-self-collision"] {
                let Cmd::Drape(options) = parse(&args(&format!("drape shirt.oxy {flag}"))).unwrap()
                else {
                    panic!("drape expected")
                };
                let s = project_settings(&doc, &options);
                assert_eq!(s.substeps, 16);
                assert_eq!(s.self_collision, enabled && flag.is_empty());
            }
        }
    }

    #[test]
    fn cli_continues_fitting_unless_controls_are_overridden() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("top.oxy");
        let mut doc = oxy_doc::sample::tank_top();
        let p = doc.pattern();
        let mut d = drape::build(p, drape::settings(p), None, &BTreeMap::new());
        for _ in 0..6 {
            d.world.step(1. / 60.);
        }
        let snap = oxy_doc::snapshot::Snapshot::capture(p, &d).unwrap();
        doc.save_fitting(&path, Some(&snap)).unwrap();
        for (self_collision, expected) in [(true, "simulated 0.2 s"), (false, "simulated 0.1 s")] {
            let line = run_drape(&DrapeArgs {
                project: Some(path.clone()),
                seconds: 0.1,
                self_collision,
                ..Default::default()
            })
            .unwrap();
            assert!(line.contains(expected), "{line}");
        }
    }

    #[test]
    fn drapes_and_exports_the_sample() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("top.obj");
        let line = run_drape(&DrapeArgs {
            sample: Some("tank-top".into()),
            seconds: 0.25,
            export: Some(out.clone()),
            self_collision: true,
            ..DrapeArgs::default()
        })
        .unwrap();
        assert!(line.contains("pieces 2"), "{line}");
        let mesh = oxy_io::import_mesh(&out).unwrap();
        assert!(mesh.triangle_count() > 1000);
        assert!(dir.path().join("top.mtl").exists());
        // The same drape as glTF.
        let glb = dir.path().join("top.glb");
        run_drape(&DrapeArgs {
            sample: Some("t-shirt".into()),
            seconds: 0.1,
            export: Some(glb.clone()),
            self_collision: true,
            ..DrapeArgs::default()
        })
        .unwrap();
        assert!(oxy_io::import_mesh(&glb).unwrap().triangle_count() > 1000);
    }
}
