# Clean-Room Policy

OxyDesigner is a **clean-room implementation** of software in the 3D garment
design category. "Clean room" means that everything in this repository is
independently created from public, non-confidential knowledge: published
academic research, open standards, general textile and pattern-making
knowledge, and our own specifications. Nothing comes from another product's
code, binaries, assets or protected expression.

*This document is an engineering policy, not legal advice. Before commercial
release, have qualified counsel review it.*

## 1. Allowed sources

- Peer-reviewed papers, theses, textbooks (cloth simulation, geometry
  processing, rendering, pattern drafting).
- Open standards and specifications (glTF, USD, DXF/AAMA/ASTM, SVG, PDF,
  textile test standards).
- Open-source code under licences compatible with ours, with attribution, as
  dependencies or with recorded provenance. GPL/AGPL code may not be copied
  into this repository.
- General, user-level knowledge of what garment CAD software does (for example,
  "you can sew two edges together", "fabrics have stretch and bending
  parameters"). Functional ideas and industry-standard workflows are not
  protected expression.
- Our own experiments, measurements and designs.

## 2. Prohibited

Contributors must **not**:

1. Decompile, disassemble, debug, sniff or otherwise reverse engineer any
   commercial garment-design software, plugins or SDKs.
2. Read, copy or derive from leaked or proprietary source code, headers, SDK
   docs under NDA, or internal documents of any such vendor.
3. Copy UI layouts, icons, illustrations, tool names that are trademarks or
   distinctive branding, menu wording, tooltips, documentation text,
   screenshots or videos into the project.
4. Use or redistribute bundled assets of other products (avatars, fabrics
   presets/parameter values, garments, textures, sample projects, motion
   files) or anything derived from them.
5. Reverse engineer or implement proprietary file formats of such products.
6. Contribute work if you are bound by an employment agreement or NDA with a
   vendor in this space that conflicts with doing so. If in doubt, ask the
   maintainers before contributing.
7. Present OxyDesigner as compatible with, endorsed by or a replacement
   "version" of a trademarked product in marketing or UI.

## 3. Process

- **Specification first.** Each feature has a spec (issue or doc section)
  written in our own words, describing behaviour and citing allowed sources.
  Implementers work from the spec and the cited literature.
- **Separation (recommended for high-risk features).** If a contributor has
  extensive past exposure to a competitor's internals (e.g. former employees),
  they may write behavioural specs from public knowledge but should not
  implement the corresponding code.
- **Contributor attestation.** Every PR template includes a checkbox:
  *"I confirm this contribution complies with docs/CLEAN_ROOM_POLICY.md."*
  Use DCO sign-off (`git commit -s`).
- **Asset provenance.** Every file under `assets/` has an entry in
  `assets/PROVENANCE.md`: author, creation method, licence, date. Only
  original or CC0/CC-BY assets with compatible licences are allowed.
- **Naming.** Use our own terminology (see [GLOSSARY.md](GLOSSARY.md)) and
  generic industry terms. Avoid distinctive product-specific feature names.
- **Review.** Reviewers check new UI strings, icons and assets against this
  policy. Suspect contributions are reverted and investigated.

## 4. Reporting

If you believe content in this repository violates this policy, open a
confidential report to the maintainers (security contact in `SECURITY.md`,
to be added). We will remove questionable content promptly while it is
investigated.
