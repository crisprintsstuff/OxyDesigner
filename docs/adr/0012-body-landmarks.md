# ADR-0012: Body landmarks and fitting

- **Status:** Proposed
- **Date:** 2026-12-26

## Context
Arrangements were numbers tuned to the placeholder. On an imported body the
sleeves floated beside the arms and the panels covered the chin, so every
piece had to be placed again by hand before a drape could work.

## Decision
A body is described by its joint positions (`oxy_avatar::Landmarks`): neck,
shoulders, elbows, wrists, hips, knees and ankles. They come from the file's
skeleton, or are measured on the mesh when it has none, and are saved with
the avatar (format 1.8). Measurements and part axes are derived from the
landmarks and the mesh and are never saved.

Importing an avatar corrects its units, up axis, facing and floor, then moves
the garment in the same undo step (`PatternCommand::FitAvatar`). Each piece
keeps its place relative to the body part it is nearest to. The result is
still an ordinary `Arrangement`, so simulation and older readers need no
special case. A mesh without recognisable landmarks is a prop: it is used as
imported and pieces stay put until its joints are placed by hand.

## Alternatives considered
- **Store the body part on each piece** and derive the arrangement. Pieces
  would follow later landmark edits, but every manual move would need a
  second, relative set of numbers and older versions could not open the file.
- **Landmarks from the skeleton only.** Simpler, but OBJ and unrigged glTF
  bodies would stay unusable.

## Consequences
- Moving a joint by hand (`PatternCommand::SetLandmarks`) is a change to the
  avatar and reuses `FitAvatar`. Pieces on parts it does not affect keep their
  exact arrangement, and so their pins and drape. The mesh is shared between
  versions, so an undo step stores joints only.
- Hand-placed joints only have to pass `Landmarks::check`, so measuring must
  cope with joints that miss the body.
- Moving a piece to another body clears its pins, as any placement does.
- Joint names are matched against common naming patterns. A rig that uses
  others falls back to measuring the mesh.
- Mesh measuring assumes a standing A- or T-pose with the arms clear of the
  trunk.
