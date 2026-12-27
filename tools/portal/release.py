"""Build and verify one native worker, or attach all three verified archives."""
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import time
import zipfile

HERE = Path(__file__).resolve().parent
TOOL = json.loads((HERE / "tool.json").read_text())
REPO = TOOL["repo"]
OWNER = 3594146
BOT = 41898282
MINIMUM = "0.0.1-alpha.1"
TARGETS = ("linux-x86_64", "windows-x86_64", "macos-universal")
DIST = Path("dist")
NUMBER = r"(?:0|[1-9][0-9]*)"
IDENT = rf"(?:{NUMBER}|[0-9A-Za-z-]*[A-Za-z-][0-9A-Za-z-]*)"
VERSION = rf"{NUMBER}\.{NUMBER}\.{NUMBER}(?:-{IDENT}(?:\.{IDENT})*)?"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def run(*args):
    subprocess.run(args, check=True)


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def archive(version, target):
    return DIST / f"{TOOL['id']}-{version}-{target}.portalapp"


def architecture(worker, target):
    with worker.open("rb") as f:
        if target == "linux-x86_64":
            require(f.read(6) == b"\x7fELF\x02\x01", "expected ELF64 little-endian")
            f.seek(18)
            require(f.read(2) == b"\x3e\x00", "expected x86-64")
        elif target == "windows-x86_64":
            require(f.read(2) == b"MZ", "expected PE")
            f.seek(60)
            offset, = struct.unpack("<I", f.read(4))
            f.seek(offset)
            require(f.read(6) == b"PE\0\0\x64\x86", "expected PE AMD64")
        else:
            require(target == "macos-universal", "unknown platform")
            require(set(output("lipo", "-archs", worker).split()) == {"arm64", "x86_64"},
                    "missing universal slice")
            run("codesign", "--verify", "--strict", "--all-architectures", worker)


def verify(worker, version, target, inspected):
    entry = "bin/worker.exe" if target == TARGETS[1] else "bin/worker"
    expected = dict(format_version=1, tool_id=TOOL["id"], version=version,
                    target=target, protocol="v1", min_portal=MINIMUM,
                    entrypoint=entry, size=worker.stat().st_size, sha256=digest(worker))
    require(inspected == expected, "inspect disagrees with build")
    path = archive(version, target)
    with zipfile.ZipFile(path) as z:
        require(sorted(z.namelist()) == [entry, "manifest.json"], "unexpected members")
        require(json.loads(z.read("manifest.json")) == expected, "wrong manifest")
        require(z.getinfo(entry).file_size == expected["size"], "worker size changed")
        with z.open(entry) as f:
            actual = hashlib.file_digest(f, "sha256").hexdigest()
        require(actual == expected["sha256"], "worker bytes changed")
    path.with_suffix(".sha256").write_text(digest(path), encoding="ascii")


def pack(version, target, worker):
    require(re.fullmatch(VERSION, version) and target in TARGETS, "invalid package")
    worker = Path(worker).resolve()
    architecture(worker, target)
    require(subprocess.check_output([worker, "--version"], text=True)
            == f"{TOOL['name']} {version} portal-v1\n", "wrong executable")
    DIST.mkdir(exist_ok=True)
    run("portalapp", "pack", TOOL["id"], version, target, "v1", MINIMUM, worker, DIST)
    verify(worker, version, target,
           json.loads(output("portalapp", "inspect", archive(version, target))))


def api(resource=""):
    return json.loads(output("gh", "api", f"repos/{REPO}{resource}"))


def publisher(repo):
    require(repo["full_name"] == REPO and repo["id"] == TOOL["repo_id"]
            and not repo["private"] and repo["owner"]["id"] == OWNER
            and repo["owner"]["login"] == "crisprintsstuff", "unexpected publisher")


def release_assets(release, tag, release_id):
    require(release["id"] == release_id and release["tag_name"] == tag
            and not release["draft"] and release["author"]["id"] == OWNER
            and release["author"]["login"] == "crisprintsstuff", "unexpected release")
    return {a["name"]: a for a in release["assets"]}


def matches(asset, size, checksum):
    return (asset["state"] == "uploaded" and asset["size"] == size
            and asset["digest"] == f"sha256:{checksum}"
            and asset["uploader"]["id"] in (OWNER, BOT))


def publish():
    require(os.environ["GITHUB_EVENT_NAME"] == "release", "expected release")
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    tag = event["release"]["tag_name"]
    require(event["action"] == "published" and re.fullmatch("v" + VERSION, tag),
            "expected published SemVer release without build metadata")
    publisher(api())
    release_id = event["release"]["id"]
    release_assets(event["release"], tag, release_id)
    require(output("git", "rev-parse", "HEAD") == os.environ["GITHUB_SHA"]
            == api(f"/commits/{tag}")["sha"], "release tag changed")

    def assets():
        return release_assets(api(f"/releases/tags/{tag}"), tag, release_id)

    existing = assets()
    expected = {}
    missing = []
    for target in TARGETS:
        path = archive(tag[1:], target)
        checksum = digest(path)
        require(checksum == path.with_suffix(".sha256").read_text(encoding="ascii"),
                f"artifact changed: {path}")
        expected[path.name] = (path.stat().st_size, checksum)
        if path.name in existing:
            require(matches(existing[path.name], *expected[path.name]),
                    f"refusing to replace {path.name}")
        else:
            missing.append(path)
    if missing:
        run("gh", "release", "upload", "--repo", REPO, "--", tag, *missing)
    for _ in range(6):
        live = assets()
        if all(name in live and matches(live[name], *spec) for name, spec in expected.items()):
            return
        time.sleep(5)
    raise ValueError("GitHub asset state, uploader, size or SHA-256 mismatch")


if __name__ == "__main__":
    if sys.argv[1:] == ["publish"]:
        publish()
    elif sys.argv[1] == "pack":
        pack(*sys.argv[2:])
    else:
        raise SystemExit("expected pack VERSION TARGET WORKER or publish")
