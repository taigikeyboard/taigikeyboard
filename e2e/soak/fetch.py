"""Fetches the desktop installers a soak run tests.

  beta       the newest draft `desktop-*` release (docs/architecture/desktop-release.md)
  <version>  release `desktop-<version>`, draft or published (`2026.12.0`)
  main       tonight's nightly build of main (docs/architecture/nightly-builds.md)

Drafts have no public URL and a tag is not unique among drafts, so release
assets are fetched by asset id through the authenticated API
(tools/release/beta-release.sh warns about `gh release download <tag>`).
"""

from __future__ import annotations

import hashlib
import json
import subprocess
import re
import urllib.request
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
NIGHTLY = "https://nightly.taigikeyboard.tw"
# The installer each soak target needs, by role; release names follow
# tools/release/lib/desktop-release.sh, nightly names nightly-builds.md.
RELEASE_ASSETS = {
    "macos": "TaigiKeyboard-{v}.pkg",
    "windows": "TaigiKeyboard-{v}.exe",
    "deb-amd64": "taigikeyboard_{v}_amd64.deb",
    "deb-arm64": "taigikeyboard_{v}_arm64.deb",
}
NIGHTLY_ASSETS = {
    "macos": "TaigiKeyboard-nightly.pkg",
    "windows": "TaigiKeyboard-nightly.exe",
    "deb-amd64": "taigikeyboard-nightly_amd64.deb",
    "deb-arm64": "taigikeyboard-nightly_arm64.deb",
}


class StaleNightly(Exception):
    """The nightly build is older than origin/main; the user decides whether to rebuild."""


def gh_json(*arguments: str):
    return json.loads(subprocess.run(["gh", *arguments], capture_output=True, text=True, check=True, cwd=REPO_ROOT).stdout)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as data:
        for block in iter(lambda: data.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def pick_release(version: str) -> dict:
    releases = gh_json("api", "repos/{owner}/{repo}/releases?per_page=40")
    desktop = [r for r in releases if r["tag_name"].startswith("desktop-")]
    if version == "beta":
        drafts = [r for r in desktop if r["draft"]]
        if not drafts:
            raise SystemExit("no draft desktop release to test — is a beta staged? (`gh release list`)")
        return max(drafts, key=lambda r: r["created_at"])
    tag = f"desktop-{version.removeprefix('desktop-')}"
    matches = [r for r in desktop if r["tag_name"] == tag]
    if not matches:
        raise SystemExit(f"no release {tag} (`gh release list` shows the desktop versions)")
    return max(matches, key=lambda r: r["created_at"])


def fetch_release(version: str, out: Path, roles: set[str]) -> dict:
    release = pick_release(version)
    short = release["tag_name"].removeprefix("desktop-")
    by_name = {asset["name"]: asset for asset in release["assets"]}
    files = {}
    for role, pattern in RELEASE_ASSETS.items():
        if role not in roles:
            continue
        name = pattern.format(v=short)
        asset = by_name.get(name)
        if asset is None:
            continue
        path = out / name
        with path.open("wb") as target:
            subprocess.run(["gh", "api", "-H", "Accept: application/octet-stream",
                            f"repos/{{owner}}/{{repo}}/releases/assets/{asset['id']}"], stdout=target, check=True, cwd=REPO_ROOT)
        files[role] = {"path": str(path), "sha256": sha256(path)}
    # A published release's tag names its commit; a draft has no tag yet and
    # its target may be a branch name, which says nothing about the build.
    target = release["target_commitish"]
    tagged = subprocess.run(["git", "rev-parse", "--verify", "-q", f"refs/tags/{release['tag_name']}^{{commit}}"],
                            capture_output=True, text=True, check=False, cwd=REPO_ROOT).stdout.strip()
    commit = tagged or (target if re.fullmatch(r"[0-9a-f]{40}", target) else f"{target} (branch at staging time)")
    return {"label": f"{release['tag_name']}{' (draft)' if release['draft'] else ''}", "version": short,
            "commit": commit, "files": files}


def fetch_nightly(out: Path, roles: set[str], accept_stale: bool) -> dict:
    with urllib.request.urlopen(f"{NIGHTLY}/build.json", timeout=30) as response:
        build = json.load(response)
    subprocess.run(["git", "fetch", "-q", "origin", "main"], check=True, cwd=REPO_ROOT)
    main = subprocess.run(["git", "rev-parse", "origin/main"], capture_output=True, text=True, check=True, cwd=REPO_ROOT).stdout.strip()
    if build["commit"] != main and not accept_stale:
        behind = subprocess.run(["git", "log", "--oneline", f"{build['commit']}..{main}"],
                                capture_output=True, text=True, check=False, cwd=REPO_ROOT).stdout.strip()
        raise StaleNightly(f"nightly is {build['commit'][:9]} (built {build.get('built')}), origin/main is {main[:9]}:\n{behind}")
    files = {}
    for role, name in NIGHTLY_ASSETS.items():
        if role not in roles:
            continue
        path = out / name
        urllib.request.urlretrieve(f"{NIGHTLY}/{name}", path)
        files[role] = {"path": str(path), "sha256": sha256(path)}
    return {"label": f"nightly {build['commit'][:9]}", "version": build.get("version", ""),
            "commit": build["commit"], "files": files}


def fetch(version: str, out: Path, roles: set[str], accept_stale: bool = False) -> dict:
    """Only the installers in `roles` (keys of RELEASE_ASSETS) are downloaded."""
    out.mkdir(parents=True, exist_ok=True)
    return fetch_nightly(out, roles, accept_stale) if version == "main" else fetch_release(version, out, roles)
