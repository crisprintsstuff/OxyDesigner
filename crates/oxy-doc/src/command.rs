use crate::fitting;
use oxy_math::{Curve2, DVec2, Transform2};
use oxy_pattern::linked;
use oxy_pattern::ops::{self, EditError};
use oxy_pattern::*;

/// An undoable edit.
pub trait Command {
    /// Short label for the history panel ("Move points").
    fn label(&self) -> String;

    /// Make the change. On error the document is left untouched.
    fn apply(&self, rec: &mut Recorder<'_>) -> Result<(), EditError>;

    /// Commands with equal keys that run back to back merge into one undo
    /// entry (until the interaction ends). `None` never merges.
    fn merge_key(&self) -> Option<String> {
        None
    }
}

/// The built-in pattern edits, one per [`oxy_pattern::ops`] operation. Shape
/// and sewing edits also change linked mirrors ([`oxy_pattern::linked`]).
#[derive(Clone, Debug, PartialEq)]
pub enum PatternCommand {
    /// Replace the embedded body or switch to the placeholder.
    SetAvatar(Option<std::sync::Arc<Avatar>>),
    /// Replace the avatar and move every piece onto the same part of the new
    /// body ([`crate::fitting::refit`]). Pieces stay put when either avatar is
    /// not shaped like a body.
    FitAvatar(Option<std::sync::Arc<Avatar>>),
    /// Move the joints of an imported avatar. Pieces keep their place relative
    /// to the body part they are on.
    SetLandmarks(oxy_avatar::Landmarks),
    /// Replace editable solver settings.
    SetSimulation(Simulation),
    /// Replace all authored pins.
    SetPins(Vec<Pin>),
    CreatePolygon {
        name: String,
        points: Vec<DVec2>,
        transform: Transform2,
    },
    /// Piece with per-edge shapes; `shapes[i]` runs from `points[i]` to `points[i + 1]`.
    CreatePiece {
        name: String,
        points: Vec<DVec2>,
        shapes: Vec<EdgeShape>,
        transform: Transform2,
    },
    CreateRectangle {
        name: String,
        size: DVec2,
        transform: Transform2,
    },
    CreateEllipse {
        name: String,
        radii: DVec2,
        transform: Transform2,
    },
    DeletePieces(Vec<PieceId>),
    /// Copy pieces as mirrors that follow later edits, with their seams.
    MirrorPieces(Vec<PieceId>),
    /// Make pieces and their mirrors independent.
    UnlinkPieces(Vec<PieceId>),
    RenamePiece(PieceId, String),
    SetTransform(PieceId, Transform2),
    /// Several pieces at once (rotate/flip a selection as one undo step).
    SetTransforms(Vec<(PieceId, Transform2)>),
    TranslatePieces(Vec<PieceId>, DVec2),
    MoveVertices(Vec<VertexId>, DVec2),
    SetEdgeShape(EdgeId, EdgeShape),
    SplitEdge(EdgeId, f64),
    SetGrainAngle(PieceId, f64),
    SetParticleDistance(PieceId, f64),
    SetArrangement(PieceId, Arrangement),
    /// One completed placement gesture, including all affected panels.
    SetArrangements(Vec<(PieceId, Arrangement)>),
    /// Assign a fabric preset to pieces.
    SetFabric(Vec<PieceId>, String),
    SetLayer(PieceId, u8),
    SetFlags(PieceId, PieceFlags),
    SetSeamAllowance(Vec<EdgeId>, Option<f64>),
    /// Notches at normalised arc lengths, usually one or a matching pair.
    AddNotches(Vec<(EdgeId, f64)>),
    /// Slide the n-th notch of an edge to a new position.
    MoveNotch(EdgeId, usize, f64),
    DeleteNotch(EdgeId, usize),
    AddInternalLine(PieceId, Curve2, LineKind),
    DeleteInternalLines(Vec<LineId>),
    /// Move or reshape an internal line (piece-local curve).
    SetLineCurve(LineId, Curve2),
    /// Crease angle in radians, or turn a line into a guide.
    SetLineFold(LineId, LineKind, f64),
    /// Cut a wedge from an edge and sew its legs together.
    CreateDart(Dart),
    AddSeam {
        side_a: Vec<SeamSegment>,
        side_b: Vec<SeamSegment>,
        reversed: bool,
    },
    /// Edit one edge interval by its index in the stored side, before reversal.
    SetSeamRange {
        seam: SeamId,
        side_b: bool,
        index: usize,
        range: SeamSegment,
    },
    /// How much longer the second side is meant to be, in metres.
    SetSeamEase(SeamId, f64),
    DeleteSeam(SeamId),
    ReverseSeam(SeamId),
}

impl Command for PatternCommand {
    fn label(&self) -> String {
        use PatternCommand::*;
        match self {
            SetAvatar(_) => "Replace avatar",
            FitAvatar(_) => "Dress avatar",
            SetLandmarks(_) => "Move joint",
            SetSimulation(_) => "Simulation settings",
            SetPins(_) => "Edit pins",
            CreatePolygon { .. }
            | CreatePiece { .. }
            | CreateRectangle { .. }
            | CreateEllipse { .. } => "Create piece",
            DeletePieces(_) => "Delete pieces",
            MirrorPieces(_) => "Add linked mirror",
            UnlinkPieces(_) => "Unlink mirror",
            RenamePiece(..) => "Rename piece",
            SetTransform(..) | TranslatePieces(..) => "Move pieces",
            SetTransforms(..) => "Transform pieces",
            MoveVertices(..) => "Move points",
            SetEdgeShape(..) => "Edit curve",
            SplitEdge(..) => "Add point",
            SetGrainAngle(..) => "Set grainline",
            SetParticleDistance(..) => "Set particle distance",
            SetArrangements(..) => "Place panels",
            SetArrangement(..) => "Arrange piece",
            SetFabric(..) => "Assign fabric",
            SetLayer(..) => "Set layer",
            SetFlags(..) => "Set piece state",
            SetSeamAllowance(..) => "Set seam allowance",
            AddNotches(..) => "Add notch",
            MoveNotch(..) => "Move notch",
            DeleteNotch(..) => "Delete notch",
            AddInternalLine(..) => "Add internal line",
            DeleteInternalLines(..) => "Delete internal line",
            SetLineCurve(..) => "Move internal line",
            SetLineFold(..) => "Set fold",
            CreateDart(..) => "Add dart",
            AddSeam { .. } => "Sew",
            SetSeamRange { .. } => "Edit sewing range",
            SetSeamEase(..) => "Set ease",
            DeleteSeam(..) => "Delete seam",
            ReverseSeam(..) => "Reverse seam",
        }
        .to_owned()
    }

    fn apply(&self, rec: &mut Recorder<'_>) -> Result<(), EditError> {
        use PatternCommand::*;
        match self {
            SetAvatar(a) => {
                rec.scene_mut().avatar = a.clone();
                rec.pattern()
                    .scene()
                    .validate(rec.pattern())
                    .map_err(EditError::InvalidParameter)
            }
            FitAvatar(a) => {
                let from = fitting::body_of(rec.pattern().scene().avatar.as_deref());
                SetAvatar(a.clone()).apply(rec)?;
                if let (Some(from), Some(to)) = (from, fitting::body_of(a.as_deref())) {
                    for (id, arrangement) in fitting::refit(rec.pattern(), &from, &to) {
                        ops::set_arrangement(rec, id, arrangement)?;
                    }
                }
                Ok(())
            }
            SetLandmarks(l) => {
                let Some(avatar) = rec.pattern().scene().avatar.as_deref() else {
                    return Err(EditError::InvalidParameter(
                        "the placeholder's joints are fixed".into(),
                    ));
                };
                let avatar = Avatar {
                    landmarks: Some(*l),
                    ..avatar.clone()
                };
                FitAvatar(Some(avatar.into())).apply(rec)
            }
            SetSimulation(s) => {
                rec.scene_mut().simulation = *s;
                rec.pattern()
                    .scene()
                    .validate_controls(rec.pattern())
                    .map_err(EditError::InvalidParameter)
            }
            SetPins(pins) => {
                rec.scene_mut().pins.clone_from(pins);
                rec.pattern()
                    .scene()
                    .validate_controls(rec.pattern())
                    .map_err(EditError::InvalidParameter)
            }
            CreatePolygon {
                name,
                points,
                transform,
            } => ops::create_polygon_piece(rec, name, points, *transform).map(drop),
            CreatePiece {
                name,
                points,
                shapes,
                transform,
            } => ops::create_piece(rec, name, points, shapes, *transform).map(drop),
            CreateRectangle {
                name,
                size,
                transform,
            } => ops::create_rectangle(rec, name, *size, *transform).map(drop),
            CreateEllipse {
                name,
                radii,
                transform,
            } => ops::create_ellipse(rec, name, *radii, *transform).map(drop),
            DeletePieces(ids) => ids.iter().try_for_each(|&p| ops::delete_piece(rec, p)),
            MirrorPieces(ids) => linked::mirror_pieces(rec, ids).map(drop),
            UnlinkPieces(ids) => linked::unlink_pieces(rec, ids),
            RenamePiece(p, name) => ops::rename_piece(rec, *p, name),
            SetTransform(p, t) => ops::set_piece_transform(rec, *p, *t),
            SetTransforms(list) => list
                .iter()
                .try_for_each(|(p, t)| ops::set_piece_transform(rec, *p, *t)),
            TranslatePieces(ids, d) => ops::translate_pieces(rec, ids, *d),
            MoveVertices(ids, d) => linked::move_vertices(rec, ids, *d),
            SetEdgeShape(e, s) => linked::set_edge_shape(rec, *e, *s),
            SplitEdge(e, u) => linked::split_edge(rec, *e, *u).map(drop),
            SetGrainAngle(p, a) => linked::set_grain_angle(rec, *p, *a),
            SetParticleDistance(p, d) => linked::set_particle_distance(rec, *p, *d),
            SetArrangements(list) => list
                .iter()
                .try_for_each(|&(id, a)| ops::set_arrangement(rec, id, a)),
            SetArrangement(p, a) => ops::set_arrangement(rec, *p, *a),
            SetFabric(ps, f) => ps.iter().try_for_each(|&p| ops::set_fabric(rec, p, f)),
            SetLayer(p, l) => ops::set_layer(rec, *p, *l),
            SetFlags(p, f) => ops::set_piece_flags(rec, *p, *f),
            SetSeamAllowance(es, w) => linked::set_seam_allowance(rec, es, *w),
            AddNotches(list) => linked::add_notches(rec, list),
            MoveNotch(e, i, u) => linked::move_notch(rec, *e, *i, *u),
            DeleteNotch(e, i) => linked::delete_notch(rec, *e, *i),
            AddInternalLine(p, c, k) => linked::add_internal_line(rec, *p, *c, *k).map(drop),
            DeleteInternalLines(ids) => linked::delete_internal_lines(rec, ids),
            SetLineCurve(l, c) => linked::set_line_curve(rec, *l, *c),
            SetLineFold(l, k, a) => linked::set_line_fold(rec, *l, *k, *a),
            CreateDart(d) => linked::create_dart(rec, *d).map(drop),
            AddSeam {
                side_a,
                side_b,
                reversed,
            } => linked::add_seam(rec, side_a.clone(), side_b.clone(), *reversed).map(drop),
            SetSeamRange {
                seam,
                side_b,
                index,
                range,
            } => linked::set_seam_range(rec, *seam, *side_b, *index, *range),
            SetSeamEase(s, ease) => linked::set_seam_ease(rec, *s, *ease),
            DeleteSeam(s) => linked::delete_seam(rec, *s),
            ReverseSeam(s) => linked::reverse_seam(rec, *s),
        }
    }

    fn merge_key(&self) -> Option<String> {
        use PatternCommand::*;
        // Continuous drags emit many small moves of the same selection.
        match self {
            TranslatePieces(ids, _) => Some(format!("translate {ids:?}")),
            MoveVertices(ids, _) => Some(format!("move {ids:?}")),
            SetEdgeShape(e, _) => Some(format!("shape {e:?}")),
            SetLineCurve(l, _) => Some(format!("line {l:?}")),
            SetLineFold(l, k, _) => Some(format!("fold {l:?} {k:?}")),
            MoveNotch(e, i, _) => Some(format!("notch {e:?} {i}")),
            SetSeamEase(s, _) => Some(format!("ease {s:?}")),
            SetTransform(p, _) => Some(format!("transform {p:?}")),
            SetSimulation(_) => Some("simulation".into()),
            // Slider drags in the inspector.
            SetArrangement(p, _) => Some(format!("arrange {p:?}")),
            SetParticleDistance(p, _) => Some(format!("particle distance {p:?}")),
            _ => None,
        }
    }
}
