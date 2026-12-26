# ADR-0013: Notch matching and ease

- **Status:** Proposed
- **Date:** 2026-12-26

## Context
A seam used to spread both sides evenly over their whole length. Sleeve caps,
gathers and princess seams need particular points to meet, with the extra
length held between them. Unequal sides are also sometimes intended and
sometimes a drafting mistake, and the length check could not tell which.

## Decision
Notches need no stored pairing. In sewing order, the n-th notch on one side of
a seam meets the n-th on the other when both sides have equally many. The
cloth is spread evenly from one pair to the next (`Pattern::seam_match`).
With unequal counts nothing is matched, the seam is spread evenly as before,
and the pattern check says so. A notch on a corner between two edges of a side
counts; one at the end of a seam does not, because ends meet anyway.

`Seam::ease` is how much longer the second side is meant to be. It never
changes how the seam is sewn. It only sets which difference is reported.

## Alternatives considered
- **Store notch pairs by ID.** Survives unequal counts, but splitting,
  mirroring and re-sewing an edge would all have to maintain the references,
  and a paper pattern has no such links to import.
- **Match nearest notches when counts differ.** Quietly changes which points
  meet while a pair is being placed.
- **Let ease change the edge lengths.** The 2D pattern is the source of truth
  (ADR-0006), so a sewing setting must not redraft it.

## Consequences
- Adding a notch to one side of a matched seam unmatches it until its partner
  exists. The Notch tool can place both at once.
- Notches change the seam links, so a saved drape from before is not restored.
- Other tools can read `Pattern::sewn_to` to find the point sewn to an edge
  position.
- Older versions open format 1.9 files, spread notched seams evenly and drop
  the ease on save.
