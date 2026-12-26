//! The inspector on the right: a browser card above a properties card, with
//! contents for the active workspace (the same layout as OxyCharacter).

use eframe::egui::{self, Margin, RichText};
use oxy_doc::{PatternCommand, SelItem};
use oxy_math::DVec2;
use oxy_pattern::{Arrangement, PieceFlags, PieceId, SeamId};

use crate::app::{OxyApp, Workspace};
use crate::canvas_tools::{SEAM_COLORS, SewMode, ToolKind, fmt_mm};
use crate::garment::Tool3d;
use crate::theme::{self, ACCENT, TEXT, TEXT_DIM, WARN};

impl OxyApp {
    pub(crate) fn inspector(&mut self, root: &mut egui::Ui) {
        let max_width = (root.available_width() * 0.4).clamp(0.0, 460.0);
        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(320.0_f32.min(max_width))
            .size_range(260.0_f32.min(max_width)..=max_width)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(theme::CANVAS)
                    .inner_margin(Margin::same(6)),
            )
            .show(root, |ui| {
                let avail = ui.available_height();
                let gap = theme::GAP;
                let top_h = ((avail - gap) * 0.42).max(120.0);
                theme::card(ui, top_h, |ui| self.browser_card(ui));
                ui.add_space(gap);
                let rest = ui.available_height().max(80.0);
                theme::card(ui, rest, |ui| self.properties_card(ui));
            });
    }

    fn browser_card(&mut self, ui: &mut egui::Ui) {
        let title = match self.workspace {
            Workspace::Pattern => "Pieces",
            Workspace::Sewing => "Seams",
            Workspace::Fabric => "Fabric library",
            Workspace::Simulate => "Arrangement",
        };
        theme::heading(ui, title);
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .id_salt(("browser", self.workspace))
            .auto_shrink([false, false])
            .show(ui, |ui| match self.workspace {
                Workspace::Pattern | Workspace::Simulate => self.piece_list(ui),
                Workspace::Sewing => self.seam_list(ui),
                Workspace::Fabric => self.fabric_list(ui),
            });
    }

    fn properties_card(&mut self, ui: &mut egui::Ui) {
        theme::heading(ui, "Properties");
        ui.add_space(2.0);
        egui::ScrollArea::vertical()
            .id_salt(("properties", self.workspace))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.spacing_mut().slider_width = (ui.available_width() - 190.0).clamp(60.0, 160.0);
                if self.workspace != Workspace::Simulate {
                    self.notch_properties(ui);
                }
                match self.workspace {
                    Workspace::Pattern => self.piece_properties(ui),
                    Workspace::Sewing => self.seam_properties(ui),
                    Workspace::Fabric => self.fabric_properties(ui),
                    Workspace::Simulate => self.simulate_properties(ui),
                }
            });
    }

    /// Run a command, reporting failures in the status bar.
    pub(crate) fn run(&mut self, cmd: PatternCommand) {
        if let Err(e) = self.doc.execute(&cmd) {
            self.status = format!("{}: {e}", oxy_doc::Command::label(&cmd));
        }
    }

    fn single_piece(&self) -> Option<PieceId> {
        match self.doc.selection.pieces().as_slice() {
            [p] => Some(*p),
            _ => None,
        }
    }

    // ------------------------------------------------------------------ pieces

    fn piece_list(&mut self, ui: &mut egui::Ui) {
        let rows: Vec<(PieceId, String, egui::Color32, String)> = self
            .doc
            .pattern()
            .pieces()
            .map(|(id, p)| {
                let fabric = oxy_material::preset_or_default(&p.fabric);
                let trailing = if self.workspace == Workspace::Simulate {
                    position_label(&p.arrangement)
                } else if p.flags.hidden {
                    "excluded".into()
                } else if p.flags.frozen {
                    "frozen".into()
                } else {
                    format!("{:.0} mm", p.particle_distance * 1000.0)
                };
                (id, p.name.clone(), theme::color_of(fabric.color), trailing)
            })
            .collect();
        if rows.is_empty() {
            theme::caption(ui, "No pieces yet. Draw one with the rail tools.");
        }
        for (id, name, swatch, trailing) in rows {
            let selected = self.doc.selection.contains(SelItem::Piece(id));
            let resp = theme::selectable_row(ui, id, Some(swatch), &name, &trailing, selected);
            if resp.clicked() {
                self.doc.select_click(
                    Some(SelItem::Piece(id)),
                    ui.input(|i| i.modifiers.shift || i.modifiers.command),
                );
            }
        }
    }

    fn piece_properties(&mut self, ui: &mut egui::Ui) {
        if let [line] = self.doc.selection.lines()[..] {
            self.line_properties(ui, line);
            self.pattern_checks(ui);
            return;
        }
        let pieces = self.doc.selection.pieces();
        let Some(id) = self.single_piece() else {
            if pieces.is_empty() {
                theme::caption(ui, "Select a piece on the canvas or in the list.");
            } else {
                theme::caption(ui, format!("{} pieces selected", pieces.len()));
                self.transform_buttons(ui);
            }
            self.pattern_checks(ui);
            return;
        };
        let Some(piece) = self.doc.pattern().piece(id).cloned() else {
            return;
        };
        let p = self.doc.pattern();
        let size = p.piece_bounds(id).size();
        let area = p.piece_area(id);
        let perimeter: f64 = p
            .piece_edges(id)
            .iter()
            .filter_map(|e| p.edge_length(*e))
            .sum();
        let first_allowance = p
            .piece_edges(id)
            .first()
            .and_then(|e| p.edge(*e))
            .and_then(|e| e.seam_allowance);

        // Name, edited in a buffer and committed on Enter or focus loss.
        let buffer = match &mut self.rename {
            Some((pid, text)) if *pid == id => text,
            _ => {
                self.rename = Some((id, piece.name.clone()));
                &mut self.rename.as_mut().expect("just set").1
            }
        };
        let resp = ui.add(
            egui::TextEdit::singleline(buffer)
                .desired_width(f32::INFINITY)
                .hint_text("Piece name"),
        );
        if resp.lost_focus() {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                || buffer.trim().is_empty()
            {
                buffer.clone_from(&piece.name);
            } else if *buffer != piece.name {
                let name = buffer.trim().to_owned();
                self.run(PatternCommand::RenamePiece(id, name));
            }
        } else if !resp.has_focus() {
            buffer.clone_from(&piece.name);
        }
        theme::caption(
            ui,
            format!(
                "{} × {} · {:.3} m² · perimeter {}",
                fmt_mm(size.x),
                fmt_mm(size.y),
                area,
                fmt_mm(perimeter)
            ),
        );
        ui.add_space(4.0);

        egui::Grid::new("piece-props")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Particle distance").color(TEXT_DIM));
                let mut mm = piece.particle_distance * 1000.0;
                let r = ui.add(
                    egui::DragValue::new(&mut mm)
                        .range(3.0..=100.0)
                        .speed(0.2)
                        .suffix(" mm"),
                );
                if r.changed() {
                    self.run(PatternCommand::SetParticleDistance(id, mm / 1000.0));
                }
                if r.drag_stopped() || r.lost_focus() {
                    self.doc.end_interaction();
                }
                ui.end_row();

                ui.label(RichText::new("Grainline").color(TEXT_DIM));
                let mut deg = piece.grain_angle.to_degrees();
                let r = ui.add(
                    egui::DragValue::new(&mut deg)
                        .range(-180.0..=180.0)
                        .speed(0.5)
                        .suffix("°"),
                );
                if r.changed() {
                    self.run(PatternCommand::SetGrainAngle(id, deg.to_radians()));
                }
                if r.drag_stopped() || r.lost_focus() {
                    self.doc.end_interaction();
                }
                ui.end_row();

                ui.label(RichText::new("Seam allowance").color(TEXT_DIM));
                ui.horizontal(|ui| {
                    let mut on = first_allowance.is_some();
                    let mut mm = first_allowance.unwrap_or(0.01) * 1000.0;
                    let toggled = ui.checkbox(&mut on, "").changed();
                    let r = ui.add_enabled(
                        on,
                        egui::DragValue::new(&mut mm)
                            .range(1.0..=50.0)
                            .speed(0.2)
                            .suffix(" mm"),
                    );
                    if toggled || r.changed() {
                        let edges = self.doc.pattern().piece_edges(id);
                        self.run(PatternCommand::SetSeamAllowance(
                            edges,
                            on.then_some(mm / 1000.0),
                        ));
                    }
                });
                ui.end_row();

                ui.label(RichText::new("Layer").color(TEXT_DIM));
                let mut layer = piece.layer;
                if ui
                    .add(egui::DragValue::new(&mut layer).range(0..=9))
                    .changed()
                {
                    self.run(PatternCommand::SetLayer(id, layer));
                }
                ui.end_row();
            });

        ui.horizontal(|ui| {
            let flags = piece.flags;
            if theme::chip(ui, "Exclude", flags.hidden, true)
                .on_hover_text("Remove this piece and its seams from simulation. Use View → Isolate for display only.")
                .clicked()
            {
                self.run(PatternCommand::SetFlags(
                    id,
                    PieceFlags {
                        hidden: !flags.hidden,
                        ..flags
                    },
                ));
            }
            if theme::chip(ui, "Frozen", flags.frozen, true)
                .on_hover_text("Hold this piece still in 3D (it still holds seams)")
                .clicked()
            {
                self.run(PatternCommand::SetFlags(
                    id,
                    PieceFlags {
                        frozen: !flags.frozen,
                        ..flags
                    },
                ));
            }
        });
        self.transform_buttons(ui);
        self.pattern_checks(ui);
    }

    fn transform_buttons(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Rotate 90° left").clicked() {
                self.transform_selection(std::f64::consts::FRAC_PI_2, false);
            }
            if ui.button("Rotate 90° right").clicked() {
                self.transform_selection(-std::f64::consts::FRAC_PI_2, false);
            }
            if ui.button("Flip").clicked() {
                self.transform_selection(0.0, true);
            }
            if ui.button("Delete").clicked() {
                self.delete_selected();
            }
        });
        self.mirror_buttons(ui);
    }

    /// Create or remove linked mirrors of the selected pieces.
    fn mirror_buttons(&mut self, ui: &mut egui::Ui) {
        let p = self.doc.pattern();
        let pieces = self.doc.selection.pieces();
        let (linked, free): (Vec<PieceId>, Vec<PieceId>) = pieces
            .into_iter()
            .partition(|&id| p.twin_piece(id).is_some());
        if let ([id], []) = (&linked[..], &free[..])
            && let Some(twin) = p.twin_piece(*id).and_then(|t| p.piece(t))
        {
            theme::caption(
                ui,
                format!(
                    "Linked with {}. Shape, line, dart and sewing edits change both.",
                    twin.name
                ),
            );
        }
        ui.horizontal_wrapped(|ui| {
            if !free.is_empty()
                && ui
                    .button("Add linked mirror")
                    .on_hover_text("Copy to the other side of the body. Edits then change both.")
                    .clicked()
            {
                self.mirror_selected();
            }
            if !linked.is_empty()
                && ui
                    .button("Unlink mirror")
                    .on_hover_text("Keep both pieces, but edit them separately")
                    .clicked()
            {
                self.run(PatternCommand::UnlinkPieces(linked));
            }
        });
    }

    /// Mirror the selected pieces that have no linked mirror yet.
    pub(crate) fn mirror_selected(&mut self) {
        let p = self.doc.pattern();
        let mut pieces = self.doc.selection.pieces();
        pieces.retain(|&id| p.twin_piece(id).is_none());
        if pieces.is_empty() {
            return;
        }
        self.run(PatternCommand::MirrorPieces(pieces.clone()));
        let p = self.doc.pattern();
        if pieces.iter().any(|&id| p.twin_piece(id).is_none()) {
            return; // refused; `run` said why
        }
        // Seams to pieces with only one side have nothing to copy to.
        let owner = |g: &oxy_pattern::SeamSegment| p.edge(g.edge).map(|e| e.piece);
        let open = p
            .seams()
            .filter(|(_, s)| {
                let owners: Vec<_> = s.side_a.iter().chain(&s.side_b).filter_map(owner).collect();
                owners.iter().any(|id| pieces.contains(id))
                    && owners.iter().any(|&id| p.twin_piece(id).is_none())
            })
            .count();
        self.status = match open {
            0 => "Linked mirror added".into(),
            1 => "Linked mirror added · 1 seam to an unmirrored piece still needs sewing".into(),
            n => format!("Linked mirror added · {n} seams to unmirrored pieces still need sewing"),
        };
    }

    fn pattern_checks(&self, ui: &mut egui::Ui) {
        let issues = oxy_pattern::lint::lint(self.doc.pattern());
        if issues.is_empty() {
            return;
        }
        ui.add_space(6.0);
        ui.separator();
        theme::heading(ui, "Checks");
        for issue in issues.iter().take(8) {
            ui.label(
                RichText::new(format!("• {}", self.issue_text(issue)))
                    .size(11.5)
                    .color(WARN),
            );
        }
        if issues.len() > 8 {
            theme::caption(ui, format!("…and {} more", issues.len() - 8));
        }
    }

    fn issue_text(&self, issue: &oxy_pattern::lint::Issue) -> String {
        use oxy_pattern::lint::Issue;
        let p = self.doc.pattern();
        let piece = |id| {
            p.piece(id)
                .map_or("a piece".to_owned(), |pc| pc.name.clone())
        };
        match issue {
            Issue::OutlineNotClosed(id) => format!("{}: outline is not closed", piece(*id)),
            Issue::SelfIntersecting(id) => format!("{}: outline crosses itself", piece(*id)),
            Issue::ZeroLengthEdge(_) => "An edge has zero length".into(),
            Issue::SeamLengthMismatch {
                seam,
                side_a,
                side_b,
            } => {
                let ease = p.seam(*seam).map_or(0.0, |s| s.ease);
                let name = self.seam_name(*seam);
                let diff = side_b - side_a;
                if ease == 0.0 {
                    format!("{name}: sides differ by {}", fmt_mm(diff.abs()))
                } else {
                    format!(
                        "{name}: ease is {} instead of {}",
                        signed_mm(diff),
                        signed_mm(ease)
                    )
                }
            }
            Issue::NotchMismatch {
                seam,
                side_a,
                side_b,
            } => format!(
                "{}: notches do not match ({side_a} and {side_b})",
                self.seam_name(*seam)
            ),
            Issue::FoldOutsidePiece(id) => format!(
                "{}: a fold leaves the piece or runs along its edge",
                self.doc
                    .pattern()
                    .line(*id)
                    .map_or_else(|| "a piece".to_owned(), |l| piece(l.piece))
            ),
            Issue::DanglingReference(what) => format!("Broken reference: {what}"),
        }
    }

    // ------------------------------------------------------------------ seams

    fn seam_name(&self, id: SeamId) -> String {
        let p = self.doc.pattern();
        let Some(seam) = p.seam(id) else {
            return String::new();
        };
        let names = |side: &[oxy_pattern::SeamSegment]| -> Vec<String> {
            let mut out: Vec<String> = Vec::new();
            for g in side {
                let name = p
                    .edge(g.edge)
                    .and_then(|e| p.piece(e.piece))
                    .map_or_else(|| "?".to_owned(), |pc| pc.name.clone());
                if !out.contains(&name) {
                    out.push(name);
                }
            }
            out
        };
        seam_label(&names(&seam.side_a), &names(&seam.side_b))
    }

    fn seam_list(&mut self, ui: &mut egui::Ui) {
        let rows: Vec<(SeamId, String, f64, f64)> = self
            .doc
            .pattern()
            .seams()
            .map(|(id, s)| {
                let p = self.doc.pattern();
                let s = self.tools.preview(id, s);
                let diff = p.seam_side_length(&s.side_b) - p.seam_side_length(&s.side_a);
                (id, self.seam_name(id), diff, s.ease)
            })
            .collect();
        if rows.is_empty() {
            theme::caption(
                ui,
                "No seams yet. Pick the sew tool (S) and click two edges.",
            );
        }
        for (i, (id, name, diff, ease)) in rows.into_iter().enumerate() {
            let selected = self.tools.selected_seam == Some(id);
            let trailing = if ease != 0.0 && meant(diff, ease) {
                format!("ease {}", fmt_mm(ease.abs()))
            } else {
                format!("Δ {}", fmt_mm((diff - ease).abs()))
            };
            let swatch = SEAM_COLORS[i % SEAM_COLORS.len()];
            if theme::selectable_row(ui, id, Some(swatch), &name, &trailing, selected).clicked() {
                self.tools.selected_seam = Some(id);
            }
        }
    }

    fn seam_properties(&mut self, ui: &mut egui::Ui) {
        if self.tools.sew_mode != SewMode::Partial
            && ui
                .add(egui::Button::new("Sew edges").selected(
                    self.tools.kind == ToolKind::Sew && self.tools.sew_mode == SewMode::Whole,
                ))
                .on_hover_text("Sew tool (S): click an edge, then the edge to sew it to")
                .clicked()
        {
            self.tools.set_kind(ToolKind::Sew);
        }
        let p = self.doc.pattern();
        let (id, seam) = if self.tools.sew_mode == SewMode::Partial {
            let (title, color) = if self.tools.sew.on_b {
                ("Second side", theme::GOOD)
            } else {
                ("First side", ACCENT)
            };
            ui.label(RichText::new(title).strong().color(color));
            theme::caption(ui, self.tools.partial_hint());
            theme::caption(
                ui,
                "Shift-drag to add edges · Enter ends a side · Esc cancels",
            );
            (None, self.tools.partial_preview())
        } else if let Some(id) = self.tools.selected_seam
            && let Some(s) = p.seam(id)
        {
            ui.label(RichText::new(self.seam_name(id)).color(TEXT));
            (Some(id), self.tools.preview(id, s).clone())
        } else {
            theme::caption(ui, "Choose a seam here or use Inspect in either view.");
            return;
        };
        let (la, lb) = (
            p.seam_side_length(&seam.side_a),
            p.seam_side_length(&seam.side_b),
        );
        egui::Grid::new("seam-props")
            .num_columns(2)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                ui.label(RichText::new("First side").color(TEXT_DIM));
                ui.label(if seam.side_a.is_empty() {
                    "—".into()
                } else {
                    fmt_mm(la)
                });
                ui.end_row();
                ui.label(RichText::new("Second side").color(TEXT_DIM));
                ui.label(if seam.side_b.is_empty() {
                    "—".into()
                } else {
                    fmt_mm(lb)
                });
                ui.end_row();
                if seam.side_b.is_empty() {
                    return;
                }
                ui.label(RichText::new("Difference").color(TEXT_DIM));
                let diff = lb - la;
                let color = if meant(diff, seam.ease) { TEXT } else { WARN };
                ui.label(RichText::new(signed_mm(diff)).color(color))
                    .on_hover_text("Second side minus first side");
                ui.end_row();
            });
        if crate::sewing::overlaps(p, id, &seam) {
            ui.label(RichText::new("Overlapping stitches on the same edge").color(WARN));
        }
        let sections = (!seam.side_b.is_empty()).then(|| p.seam_match(&seam));
        if let Some(m) = &sections {
            if !m.matched() {
                let [a, b] = m.notches;
                ui.label(RichText::new(format!("Notches do not match: {a} and {b}")).color(WARN));
                theme::caption(
                    ui,
                    "Give both sides equally many to sew them notch to notch.",
                );
            } else if m.pairs.len() > 2 {
                section_table(ui, &m.pairs);
            } else if !meant(lb - la, 0.0) {
                theme::caption(
                    ui,
                    "The longer side is eased evenly onto the shorter one. Notches (N) hold the ease in place.",
                );
            }
        }
        let Some(id) = id else { return };
        ui.horizontal(|ui| {
            ui.label(RichText::new("Ease").color(TEXT_DIM));
            let mut mm = seam.ease * 1000.0;
            let r = ui
                .add(
                    egui::DragValue::new(&mut mm)
                        .range(-10_000.0..=10_000.0)
                        .suffix(" mm")
                        .max_decimals(1)
                        .speed(0.5),
                )
                .on_hover_text(
                    "How much longer the second side is meant to be (negative: shorter). \
                     Any other difference is reported.",
                );
            if r.changed() {
                self.run(PatternCommand::SetSeamEase(id, mm / 1000.0));
            }
            if r.drag_stopped() || r.lost_focus() {
                self.doc.end_interaction();
            }
            let diff = lb - la;
            if !meant(diff, seam.ease)
                && ui
                    .button("Use difference")
                    .on_hover_text("The sides are meant to differ by this much")
                    .clicked()
            {
                self.doc.end_interaction();
                self.run(PatternCommand::SetSeamEase(id, (diff * 1e4).round() / 1e4));
                self.doc.end_interaction();
            }
        });
        ui.horizontal(|ui| {
            if ui
                .button("Reverse")
                .on_hover_text("Sew the second side in the opposite direction")
                .clicked()
            {
                self.run(PatternCommand::ReverseSeam(id));
            }
            if ui.button("Delete seam").clicked() {
                self.run(PatternCommand::DeleteSeam(id));
                self.tools.selected_seam = None;
            }
        });
    }

    // ------------------------------------------------------------------ fabric

    fn fabric_list(&mut self, ui: &mut egui::Ui) {
        let usage = |id: &str| {
            self.doc
                .pattern()
                .pieces()
                .filter(|(_, p)| oxy_material::preset_or_default(&p.fabric).id == id)
                .count()
        };
        for f in oxy_material::presets() {
            let n = usage(&f.id);
            let trailing = if n == 0 {
                String::new()
            } else {
                format!("{n} piece{}", if n == 1 { "" } else { "s" })
            };
            let selected = self.fabric_selected == f.id;
            if theme::selectable_row(
                ui,
                &f.id,
                Some(theme::color_of(f.color)),
                &f.name,
                &trailing,
                selected,
            )
            .clicked()
            {
                self.fabric_selected = f.id.clone();
            }
        }
    }

    fn fabric_properties(&mut self, ui: &mut egui::Ui) {
        let f = oxy_material::preset_or_default(&self.fabric_selected);
        ui.label(RichText::new(&f.name).color(TEXT).strong());
        egui::Grid::new("fabric-props")
            .num_columns(2)
            .spacing([10.0, 4.0])
            .striped(false)
            .show(ui, |ui| {
                let mut row = |k: &str, v: String| {
                    ui.label(RichText::new(k).color(TEXT_DIM));
                    ui.label(v);
                    ui.end_row();
                };
                row("Weight", format!("{:.0} g/m²", f.density_gsm));
                row(
                    "Stretch (weft / warp)",
                    format!("{:.0} / {:.0} N/m", f.stretch_weft, f.stretch_warp),
                );
                row("Shear", format!("{:.0} N/m", f.shear));
                row(
                    "Bending (weft / warp)",
                    format!("{:.1} / {:.1} µN·m", f.bend_weft_unm, f.bend_warp_unm),
                );
                row("Buckling ratio", format!("{:.2}", f.buckling_ratio));
                row("Friction", format!("{:.2}", f.friction));
                row("Thickness", format!("{:.1} mm", f.thickness_mm));
            });
        theme::caption(
            ui,
            "Presets are project-authored starting points from published fabric measurement ranges.",
        );
        let pieces = self.doc.selection.pieces();
        ui.horizontal_wrapped(|ui| {
            let label = if pieces.is_empty() {
                "Assign to selection".to_owned()
            } else {
                format!("Assign to {} selected", pieces.len())
            };
            if ui
                .add_enabled(!pieces.is_empty(), egui::Button::new(label))
                .clicked()
            {
                self.run(PatternCommand::SetFabric(pieces.clone(), f.id.clone()));
            }
            if ui.button("Assign to all pieces").clicked() {
                let all: Vec<PieceId> = self.doc.pattern().pieces().map(|(id, _)| id).collect();
                self.run(PatternCommand::SetFabric(all, f.id.clone()));
            }
        });
    }

    // ------------------------------------------------------------------ simulate

    fn simulate_properties(&mut self, ui: &mut egui::Ui) {
        if self.garment.tool == Tool3d::Joints {
            self.body_properties(ui);
        }
        if let Some(id) = self.single_piece()
            && let Some(piece) = self.doc.pattern().piece(id)
        {
            let name = piece.name.clone();
            let mut a = piece.arrangement;
            ui.label(
                RichText::new(format!("Arrange “{name}”"))
                    .color(TEXT)
                    .strong(),
            );
            let before = a;
            ui.horizontal_wrapped(|ui| {
                for (label, angle, tip) in [
                    ("Front", 0.0, "In front of the avatar"),
                    ("Back", std::f64::consts::PI, "Behind the avatar"),
                    (
                        "Left",
                        std::f64::consts::FRAC_PI_2,
                        "The avatar's left side (+X)",
                    ),
                    (
                        "Right",
                        -std::f64::consts::FRAC_PI_2,
                        "The avatar's right side (−X)",
                    ),
                ] {
                    let on = a.orientation == oxy_math::glam::DQuat::IDENTITY
                        && ((wrap_angle(a.angle) - angle).abs() < 1e-3
                            || (label == "Back" && (wrap_angle(a.angle) + angle).abs() < 1e-3));
                    if theme::chip(ui, label, on, true)
                        .on_hover_text(tip)
                        .clicked()
                    {
                        a.angle = angle;
                        a.orientation = Default::default();
                    }
                }
                if theme::chip(ui, "Wrap", a.wrap, true)
                    .on_hover_text("Wrap around a cylinder; off lays the piece flat")
                    .clicked()
                {
                    a.wrap = !a.wrap;
                }
            });
            if let Some(body) = self.body() {
                theme::caption(ui, "Hang from");
                ui.horizontal_wrapped(|ui| {
                    for part in oxy_avatar::BodyPart::ALL {
                        let pattern = self.doc.pattern();
                        let on = oxy_doc::fitting::hangs_from(pattern, id, body, part);
                        if theme::chip(ui, part.label(), on, true)
                            .on_hover_text("Wrap the piece around this part, from its top down")
                            .clicked()
                        {
                            a = oxy_doc::fitting::place_on(pattern, id, body, part);
                        }
                    }
                });
            }
            let mut ended = false;
            egui::Grid::new("arrange-props")
                .num_columns(2)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    let mut deg = wrap_angle(a.angle).to_degrees();
                    ui.label(RichText::new("Angle").color(TEXT_DIM));
                    let r = ui.add(egui::Slider::new(&mut deg, -180.0..=180.0).suffix("°"));
                    if r.changed() {
                        a.angle = deg.to_radians();
                    }
                    ended |= r.drag_stopped();
                    ui.end_row();
                    let mut tilt = a.tilt.to_degrees();
                    ui.label(RichText::new("Tilt").color(TEXT_DIM))
                        .on_hover_text("Lean of the axis, for limbs held away from the body");
                    let r = ui.add(egui::Slider::new(&mut tilt, -90.0..=90.0).suffix("°"));
                    if r.changed() {
                        a.tilt = tilt.to_radians();
                    }
                    ended |= r.drag_stopped();
                    ui.end_row();
                    for (label, value, range) in [
                        ("Height", &mut a.height, 0.0..=2.4),
                        ("Distance", &mut a.radius, 0.02..=1.0),
                        ("Shift", &mut a.offset, -0.8..=0.8),
                    ] {
                        ui.label(RichText::new(label).color(TEXT_DIM));
                        let r = ui.add(
                            egui::Slider::new(value, range)
                                .clamping(egui::SliderClamping::Edits)
                                .suffix(" m"),
                        );
                        ended |= r.drag_stopped();
                        ui.end_row();
                    }
                    ui.label(RichText::new("Axis x / z").color(TEXT_DIM));
                    ui.horizontal(|ui| {
                        let DVec2 { x, y } = &mut a.axis;
                        ended |= ui
                            .add(egui::DragValue::new(x).speed(0.005).suffix(" m"))
                            .drag_stopped();
                        ended |= ui
                            .add(egui::DragValue::new(y).speed(0.005).suffix(" m"))
                            .drag_stopped();
                    });
                    ui.end_row();
                });
            if a != before {
                self.run(PatternCommand::SetArrangement(id, a));
            }
            if ended {
                self.doc.end_interaction();
            }
            ui.add_space(4.0);
            ui.separator();
        } else {
            theme::caption(ui, "Select one piece to arrange it around the avatar.");
            ui.separator();
        }

        if self.garment.tool != Tool3d::Joints {
            self.body_properties(ui);
        }

        theme::heading(ui, "Simulation");
        ui.horizontal_wrapped(|ui| {
            let running = self.garment.running;
            if ui
                .add(
                    egui::Button::new(if running { "Pause" } else { "Simulate" }).selected(running),
                )
                .on_hover_text("Space")
                .clicked()
            {
                self.garment.running = !running;
            }
            if ui
                .button("Reset drape")
                .on_hover_text("Restart every piece from its arrangement")
                .clicked()
            {
                self.garment.reset();
            }
            if ui.button("Clear pins").clicked() {
                self.run(PatternCommand::SetPins(Vec::new()));
            }
        });
        let mut settings = self.doc.pattern().scene().simulation;
        egui::Grid::new("sim-props")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                let s = &mut settings;
                ui.label(RichText::new("Substeps").color(TEXT_DIM));
                ui.add(egui::Slider::new(&mut s.substeps, 4..=30));
                ui.end_row();
                ui.label(RichText::new("Sewing speed").color(TEXT_DIM));
                ui.add(egui::Slider::new(&mut s.sewing_speed, 0.05..=3.0).suffix(" m/s"));
                ui.end_row();
                ui.label(RichText::new("Air damping").color(TEXT_DIM));
                ui.add(egui::Slider::new(&mut s.damping, 0.0..=5.0).suffix(" /s"));
                ui.end_row();
            });
        ui.horizontal_wrapped(|ui| {
            let s = &mut settings;
            let gravity_on = s.gravity;
            if theme::chip(ui, "Gravity", gravity_on, true).clicked() {
                s.gravity = !gravity_on;
            }
            if theme::chip(ui, "Floor", s.floor, true).clicked() {
                s.floor = !s.floor;
            }
            if theme::chip(ui, "Self collision", s.self_collision, true)
                .on_hover_text("Keep cloth from passing through cloth (starts once seams close)")
                .clicked()
            {
                s.self_collision = !s.self_collision;
            }
            if theme::chip(ui, "Show garment", self.garment.visible, true).clicked() {
                self.garment.visible = !self.garment.visible;
            }
        });
        if settings != self.doc.pattern().scene().simulation {
            self.run(PatternCommand::SetSimulation(settings));
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.doc.end_interaction();
        }
        if let Some(d) = self.garment.drape() {
            let st = d.stats;
            ui.add_space(4.0);
            let line = format!(
                "{} particles · {} seam links · {} contacts ({} cloth)\nwidest seam gap {} · {:.1} s simulated{}",
                d.particle_count(),
                d.seam_links,
                st.contacts,
                st.self_contacts,
                fmt_mm(f64::from(st.max_seam_gap)),
                d.time,
                if d.pinned_count() > 0 {
                    format!(" · {} pinned", d.pinned_count())
                } else {
                    String::new()
                }
            );
            theme::caption(ui, line);
            if d.sewing {
                ui.label(RichText::new("Sewing…").size(11.5).color(ACCENT));
            }
            if !d.unbound.is_empty() && !self.garment.is_rebuilding() {
                ui.label(
                    RichText::new(format!(
                        "Unbound pins · {}. Remove and pin again.",
                        d.unbound.len()
                    ))
                    .color(theme::WARN),
                );
                if ui.button("Remove unbound pins").clicked() {
                    let mut pins = self.doc.pattern().scene().pins.clone();
                    for lost in &d.unbound {
                        if let Some(i) = pins.iter().rposition(|p| p == lost) {
                            pins.remove(i);
                        }
                    }
                    self.run(PatternCommand::SetPins(pins));
                }
            }
        }
    }
}

/// "Front + Back – Left sleeve", or "Left sleeve (closing)" when a seam
/// joins a single piece to itself.
/// Whether a length difference is the intended ease.
fn meant(diff: f64, ease: f64) -> bool {
    (diff - ease).abs() <= oxy_pattern::lint::SEAM_LENGTH_TOLERANCE
}

/// Millimetres with a sign, for the second side of a seam minus the first.
fn signed_mm(m: f64) -> String {
    // Avoid "-0.0".
    let mm = (m * 1e4).round() / 10.0;
    if mm == 0.0 {
        "0.0 mm".into()
    } else {
        format!("{mm:+.1} mm")
    }
}

/// Lengths between matched notches, where the ease shows up.
fn section_table(ui: &mut egui::Ui, pairs: &[[f64; 2]]) {
    egui::Grid::new("seam-sections")
        .num_columns(4)
        .spacing([10.0, 2.0])
        .show(ui, |ui| {
            for head in ["Between notches", "First", "Second", "Ease"] {
                ui.label(RichText::new(head).size(11.5).color(TEXT_DIM));
            }
            ui.end_row();
            let last = pairs.len() - 1;
            for (k, w) in pairs.windows(2).enumerate() {
                let end = |i: usize| match i {
                    0 => "start".to_owned(),
                    i if i == last => "end".to_owned(),
                    i => i.to_string(),
                };
                let (a, b) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
                ui.label(format!("{} to {}", end(k), end(k + 1)));
                ui.label(format!("{:.1}", a * 1000.0));
                ui.label(format!("{:.1}", b * 1000.0));
                ui.label(signed_mm(b - a));
                ui.end_row();
            }
        });
}

fn seam_label(a: &[String], b: &[String]) -> String {
    if a.len() == 1 && a == b {
        format!("{} (closing)", a[0])
    } else {
        format!("{} – {}", a.join(" + "), b.join(" + "))
    }
}

/// Angle in (−π, π].
fn wrap_angle(a: f64) -> f64 {
    let t = std::f64::consts::TAU;
    let r = a.rem_euclid(t);
    if r > std::f64::consts::PI { r - t } else { r }
}

/// Short label for where a piece sits around the avatar.
fn position_label(a: &Arrangement) -> String {
    let deg = wrap_angle(a.angle).to_degrees();
    let side = if deg.abs() < 1.0 {
        "front".to_owned()
    } else if (deg.abs() - 180.0).abs() < 1.0 {
        "back".to_owned()
    } else if (deg - 90.0).abs() < 1.0 {
        "left".to_owned()
    } else if (deg + 90.0).abs() < 1.0 {
        "right".to_owned()
    } else {
        format!("{deg:.0}°")
    };
    format!("{side} · {:.2} m", a.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seam_labels_name_every_piece_on_each_side() {
        let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!(seam_label(&s(&["Front"]), &s(&["Back"])), "Front – Back");
        assert_eq!(
            seam_label(&s(&["Front", "Back"]), &s(&["Left sleeve"])),
            "Front + Back – Left sleeve"
        );
        assert_eq!(
            seam_label(&s(&["Sleeve"]), &s(&["Sleeve"])),
            "Sleeve (closing)"
        );
    }

    #[test]
    fn angles_wrap_and_label() {
        assert!((wrap_angle(3.0 * std::f64::consts::PI) - std::f64::consts::PI).abs() < 1e-9);
        assert!(wrap_angle(-0.1) < 0.0);
        let mut a = Arrangement::default();
        assert!(position_label(&a).starts_with("front"));
        a.angle = std::f64::consts::PI;
        assert!(position_label(&a).starts_with("back"));
        a.angle = 0.5;
        assert!(position_label(&a).starts_with("29°"));
    }
}
