# Glossary

Terms used throughout the code and docs. Code identifiers are in `monospace`.

| Term | Code | Meaning |
|------|------|---------|
| Pattern | `Pattern` | The full set of flat pieces, seams and annotations of a garment |
| Piece | `Piece` | A single flat panel of fabric cut from a pattern |
| Outline | `Piece::outline` | Closed loop of edges forming a piece boundary |
| Edge | `Edge` | Curve between two pattern vertices (line or Bézier/spline) |
| Internal line | `InternalLine` | Curve inside a piece: fold line, style line, guide |
| Notch | `Notch` | Alignment mark on an edge, used to match seams |
| Dart | — | Wedge-shaped fold or cut-out that shapes fabric to the body |
| Pleat | — | Folded tuck of fabric, built from fold lines |
| Grainline | `Piece::grain_angle` | Direction of the warp yarns in a piece |
| Warp / Weft | `*_warp`, `*_weft` | Lengthwise / crosswise yarn directions of woven fabric |
| Bias | — | 45° to the grain; governed by shear stiffness |
| Seam | `Seam` | Pairing of edge segments to be sewn together |
| Seam segment | `SeamSegment` | Parametric sub-range `[t0, t1]` of an edge used by a seam |
| N:M seam | — | Seam with several segments on either side |
| Gathering | (unequal seam sides) | Sewing a longer edge to a shorter one, producing ruffles |
| Ease | `Seam::ease` | How much longer one side of a seam is meant to be |
| Seam allowance | `Edge::seam_allowance` | Extra fabric outside the sewing line (display/export only) |
| Grading | `GradeRule`, `SizeTable` | Rules that derive other sizes from a base pattern |
| Particle distance | `Piece::particle_distance` | Target mesh edge length; controls sim resolution |
| Placement anchor | `Anchor` | Avatar-attached frame/shape used to place pieces before sewing |
| Landmark | `Landmarks` | Joint position on a body, used to measure it and place pieces |
| Arrangement | — | Initial 3D placement of pieces around the avatar |
| Sewing phase | — | Simulation period during which seam gaps are closed progressively |
| Pin | `Pin` | Constraint fixing a particle to a world position |
| Tack | `Tack` | Constraint connecting two cloth particles |
| Freeze | `PieceFlags::FROZEN` | Piece kept static but still collidable |
| Layer | `Piece::layer` | Collision ordering for multi-layer garments |
| Fold angle | `bend_rest_angle` | Rest dihedral angle along a fold line or seam |
| Buckling | `buckling_ratio` | Reduced compressive stiffness so fabric wrinkles |
| Shrinkage | `shrink_warp/weft` | Rest-shape scaling to simulate elastic or shrunk fabric |
| Strain map | — | Visualisation of stretch per triangle relative to rest |
| XPBD | `oxy-sim` | Extended Position-Based Dynamics solver |
| Substep | `SolverSettings::substeps` | Sub-division of each frame's time step |
| Compliance | `α` | Inverse stiffness in XPBD |
| BaryMap | `BaryMap` | Barycentric mapping used to transfer sim state between meshes |
| CDT | — | Constrained Delaunay Triangulation |
| SDF | `Sdf` | Signed distance field, used for avatar collision |
| CCD | — | Continuous collision detection |
