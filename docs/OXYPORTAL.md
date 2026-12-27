# OxyDesigner in OxyPortal

## Install and use

Use OxyPortal 0.0.1-alpha.1 or later with the OxyDesigner catalog entry.
Choose **Library → Refresh catalog**, select OxyDesigner and install it.
An owner must list the [tool record](../tools/portal/tool.json) separately.
The alpha's prerelease-aware catalog code is pinned at
[2a6942b](https://github.com/crisprintsstuff/OxyPortal/commit/2a6942bd59835fba5486e6b8fd6c25f059a10101).
A catalog refresh cannot add tools to a build without remote catalog support.

The tab uses the same drafting, sewing, fitting, simulation and export UI
as the desktop editor. A wgpu adapter is required. The last path in a
startup or drop batch opens in the single-document editor. Use **File → Save**
to write the project. Portal's Save request persists the current workspace
under the platform's OxyDesigner-Portal configuration directory. Its local
data directory contains `recovery/autosave.oxy`. Idle runs the autosave
timer even when the tab is hidden. Closing dirty work offers save, discard
or cancel. Cancelling a save or failing to write keeps the tab open.

## Build and verify

The [worker workspace](../tools/portal/Cargo.toml) keeps the editor's
standalone dependency graph independent. OxyPortal Contributors provide
the v1 wire crate, packer and read-only alpha installer modules under
MIT OR Apache-2.0. Pin both Cargo dependencies and both workflow checkouts
to the same reviewed commit. Keep the host version assertion, manifest
minimum and installer test in sync when raising compatibility.

Run `cargo xtask ci` and `python -m unittest discover -s tools/portal`
(Python 3.11+). The Linux PR job uses a temporary workspace version
`0.2.0-alpha.1`, builds a real worker, checks the executable version,
runs the pinned `portalapp pack` and `portalapp inspect`, and checks the
archive contents. It uses the alpha installer with an injected local tool
record, reopens its on-disk installation offline, compares the Start reply
with the manifest, decodes a frame and exercises Idle, Save and Close.
A separate test renames a piece, cancels close, saves and reopens the project.
CI restores the desktop version before its standalone screenshot check.
The simulated GitHub API tests use no release credentials.

For an all-platform rehearsal, run **Actions → Release → Run workflow**
on the intended branch. Inspect the three `portal-*` artifacts. A manual
run does not attach assets. For a local Linux run, check out the pinned
OxyPortal source read-only at `target/portal-alpha`, install the Linux
libraries in the workflow and run
`bash tools/portal/build.sh linux-x86_64 x86_64-unknown-linux-gnu`.
The script installs the pinned packaging CLI with Cargo. After a workspace
version bump run `cargo update --workspace --manifest-path tools/portal/Cargo.toml`
and commit the resulting lockfile with the desktop lockfile.

## Publish

Follow [Cutting a release](../CONTRIBUTING.md#cutting-a-release). Publish a
GitHub Release on the matching tag as crisprintsstuff (3594146). Pushing
the tag alone does not run this workflow. Stable releases and published
prereleases both qualify. Drafts and versions with build metadata are
excluded. For `v0.2.0-alpha.1` the uploaded names are

- `oxydesigner-0.2.0-alpha.1-linux-x86_64.portalapp`
- `oxydesigner-0.2.0-alpha.1-windows-x86_64.portalapp`
- `oxydesigner-0.2.0-alpha.1-macos-universal.portalapp`

The manifest and Start reply use `0.2.0-alpha.1` and the executable reports
`OxyDesigner 0.2.0-alpha.1 portal-v1`. The manifest hashes the worker
after architecture checks and any signing. macOS contains arm64 and
x86_64 slices with an ad-hoc signature. GitHub's digest covers the final ZIP.

Publication checks the public repository name, numeric ID, owner, release
author, tag commit and release ID. Only the owner and github-actions[bot]
(41898282) are accepted uploaders. A retry skips identical verified assets.
A different digest, size, uploader or state stops publication. Investigate
the discrepancy before retrying. Never overwrite a different package.
The standalone checksums and installers are unchanged.

After publication, check GitHub's uploaded state, sizes and SHA-256 digests.
Once listed, install from the Library, edit and save a copy of a project,
cancel a dirty close, reopen offline and update from an earlier version.
Test each platform's native file and confirmation dialogs. These interactive
checks are separate from the automated Linux rehearsal.
