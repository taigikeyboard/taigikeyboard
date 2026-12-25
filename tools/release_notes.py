"""Check or set a release train's version number.

Two trains, two numbers: `mobile` (iOS + Android share one) and `desktop`
(macOS + Windows + Linux + ChromeOS + the browser extension share one). They move
independently; within a train the platforms cannot drift apart."""

from __future__ import annotations

import argparse
import json
import os
import plistlib
import re
import stat
import subprocess
import sys
import tempfile
import time
from collections.abc import Iterable
from dataclasses import dataclass
from pathlib import Path

VERSION_PATTERN = re.compile(r"^v?(\d+\.\d+\.\d+)$")
# The desktop train is CalVer `YYYY.M.P` after 3.9.0 (docs/architecture/desktop-release.md
# § Version numbers). No leading zeros: Cargo reads the workspace version as
# SemVer, which refuses them.
DESKTOP_VERSION_PATTERN = re.compile(
    r"^(?P<year>[1-9]\d{3})\.(?:[1-9]|1[0-2])\.(?:0|[1-9]\d*)$"
)
FIRST_DESKTOP_CALVER_YEAR = 2026
# `MAJOR*10000 + MINOR*100 + PATCH` only stays collision-free while each of the
# lower two components fits its own decimal field: 3.1.100 and 3.2.0 both derive
# to 30200, and two releases sharing a build version is an Installer that
# silently refuses to upgrade.
MAX_MACOS_VERSION_COMPONENT = 99

# The files that hold a release train's version number. Everything else
# — the two iOS Info.plists, the macOS package name, the update manifests, the
# Windows binaries' VERSIONINFO, both About screens — derives from one of these
# at build or publish time.
ANDROID_GRADLE_FILE = "android/app/build.gradle.kts"
IOS_PROJECT_FILE = "ios/TaigiKeyboard.xcodeproj/project.pbxproj"
MACOS_INFO_PLIST_FILE = "macos/App/Info.plist"
WINDOWS_CARGO_FILE = "windows/Cargo.toml"
# The desktop train's other Cargo workspaces: the crates Windows and Linux share
# (`desktop/`) carry the same number so a crate never reports a version its
# installer does not (docs/architecture/linux-roadmap.md L2 / L11), and
# `linux/` names the `.deb` and its control `Version` (`linux/Makefile`), and
# `macos/` holds the static library the macOS input method links
# (docs/architecture/macos-desktop-core-roadmap.md D7).
DESKTOP_SHARED_CARGO_FILE = "desktop/Cargo.toml"
LINUX_CARGO_FILE = "linux/Cargo.toml"
MACOS_CARGO_FILE = "macos/Cargo.toml"
DESKTOP_CARGO_FILES = (
    WINDOWS_CARGO_FILE,
    DESKTOP_SHARED_CARGO_FILE,
    LINUX_CARGO_FILE,
    MACOS_CARGO_FILE,
)
# The Chrome Web Store packages' manifests — the ChromeOS input method and the
# browser extension: the store reads each one's `version`, and
# `tools/release/attach-web-package.sh` names the draft it attaches to from it.
CHROMEOS_MANIFEST_FILE = "web/chromeos/manifest.json"
EXTENSION_MANIFEST_FILE = "web/extension/manifest.json"
WEB_MANIFEST_FILES = (CHROMEOS_MANIFEST_FILE, EXTENSION_MANIFEST_FILE)
# The top-level `"version": "…"` line; `manifest_version` and
# `minimum_chrome_version` do not match because of the leading quote.
WEB_MANIFEST_VERSION_PATTERN = re.compile(
    r'^\s*"version"\s*:\s*"(?P<value>[^"]*)"', re.MULTILINE
)
# Off the train, with its own version, but its lockfile pins the desktop crates.
DESKTOP_LINKED_CARGO_FILES = ("web/Cargo.toml",)
# Which files a train owns. A version write touches exactly one train's files
# (desktop: plus the lockfiles refresh_desktop_lockfiles rewrites — the file
# pattern desktop-train.yml's `cut` job admits must cover both)
# and leaves the other train's alone (USER 2026-08-29: mobile and desktop are
# numbered separately so each can ship on its own cadence).
TRAIN_FILES = {
    "mobile": (ANDROID_GRADLE_FILE, IOS_PROJECT_FILE),
    "desktop": (MACOS_INFO_PLIST_FILE, *DESKTOP_CARGO_FILES, *WEB_MANIFEST_FILES),
}
TRAIN_CHOICES = tuple(TRAIN_FILES)
# Each shipping iOS target carries a Debug and a Release build-settings block, so
# its bundle identifier appears in exactly two. The test target keeps its own
# `MARKETING_VERSION = 1.0` and is deliberately absent from this mapping.
IOS_SHIPPING_BLOCK_COUNTS = {
    "com.siansiansu.TaigiKeyboard": 2,
    "com.siansiansu.TaigiKeyboard.TaigiKeyboardExtension": 2,
}
IOS_BUILD_SETTINGS_PATTERN = re.compile(
    r"buildSettings = \{(?P<body>.*?)\n\s*\};", re.DOTALL
)
ANDROID_VERSION_NAME_PATTERN = re.compile(
    r'^\s*versionName\s*=\s*"(?P<value>[^"]*)"', re.MULTILINE
)
# A literal, never an expression: the Play bundle and the GitHub APK of one
# commit must carry the same code.
ANDROID_VERSION_CODE_PATTERN = re.compile(
    r"^\s*versionCode\s*=\s*(?P<value>\d+)[ \t]*$", re.MULTILINE
)
# The workspace version: the first `version = "…"` inside `[workspace.package]`
# (every Windows crate inherits it with `version.workspace = true`).
WINDOWS_WORKSPACE_VERSION_PATTERN = re.compile(
    r'^\[workspace\.package\]\n(?:(?!\[)[^\n]*\n)*?version = "(?P<value>[^"]*)"',
    re.MULTILINE,
)
# The iOS build number is a constant: App Store Connect numbers the uploads of a
# marketing version itself, so nothing here has to track them.
IOS_BUILD_NUMBER = "1"


class ReleaseNotesError(ValueError):
    """Raised when a release train's version input or project files are unusable."""


def normalize_version(raw_version: str) -> str:
    match = VERSION_PATTERN.fullmatch(raw_version)
    if match is None:
        raise ReleaseNotesError(
            f"version must use vMAJOR.MINOR.PATCH or MAJOR.MINOR.PATCH: {raw_version!r}",
        )
    return match.group(1)


def require_desktop_calver(version: str) -> None:
    """Refuse a desktop version that is not `YYYY.M.P`; takes a normalized version."""
    match = DESKTOP_VERSION_PATTERN.fullmatch(version)
    if match is None or int(match["year"]) < FIRST_DESKTOP_CALVER_YEAR:
        raise ReleaseNotesError(
            f"desktop version must be YYYY.M.P — year {FIRST_DESKTOP_CALVER_YEAR} or later, "
            f"month 1-12, no leading zeros (e.g. 2026.12.0, patch 2026.12.1): {version!r}",
        )


def read_text_file(repo_root: Path, relative_path: str) -> str:
    path = repo_root / relative_path
    try:
        return path.read_text(encoding="utf-8")
    except FileNotFoundError as error:
        raise ReleaseNotesError(f"missing {relative_path}: {path}") from error
    except (OSError, UnicodeDecodeError) as error:
        raise ReleaseNotesError(f"cannot read {path}: {error}") from error


def _ios_setting_pattern(name: str) -> re.Pattern[str]:
    return re.compile(rf"\n\s*{name} = (?P<value>[^;\n]*);")


def _plist_value_pattern(key: str) -> re.Pattern[str]:
    return re.compile(
        rf"<key>{re.escape(key)}</key>\s*<string>(?P<value>[^<]*)</string>"
    )


def _require_xml_plist(plist_source: str) -> None:
    """A binary plist has no text to edit around, and rewriting it through
    plistlib would drop the comments this file is written to carry."""
    if not plist_source.lstrip().startswith("<?xml"):
        raise ReleaseNotesError(
            f"{MACOS_INFO_PLIST_FILE} is not XML text; convert it with "
            "`plutil -convert xml1` before setting a version",
        )


def _plist_value(plist_source: str, key: str) -> str:
    return _sole_match(
        _plist_value_pattern(key),
        plist_source,
        f"{key} entry in {MACOS_INFO_PLIST_FILE}",
    ).group("value")


def _sole_match(
    pattern: re.Pattern[str], source: str, description: str
) -> re.Match[str]:
    matches = list(pattern.finditer(source))
    if len(matches) != 1:
        raise ReleaseNotesError(
            f"expected exactly one {description}; found {len(matches)}",
        )
    return matches[0]


def _replaced_value(match: re.Match[str], source: str, new_value: str) -> str:
    """`source` with this match's `value` group swapped; every other byte kept."""
    return source[: match.start("value")] + new_value + source[match.end("value") :]


def parse_workspace_version(cargo_source: str, cargo_file: str = WINDOWS_CARGO_FILE) -> str:
    return _sole_match(
        WINDOWS_WORKSPACE_VERSION_PATTERN,
        cargo_source,
        f"[workspace.package] version in {cargo_file}",
    ).group("value")


def render_workspace_cargo(
    cargo_source: str, version: str, cargo_file: str = WINDOWS_CARGO_FILE
) -> str:
    return _replaced_value(
        _sole_match(
            WINDOWS_WORKSPACE_VERSION_PATTERN,
            cargo_source,
            f"[workspace.package] version in {cargo_file}",
        ),
        cargo_source,
        version,
    )


def _web_manifest_version_match(manifest_source: str, manifest_file: str) -> re.Match[str]:
    return _sole_match(
        WEB_MANIFEST_VERSION_PATTERN,
        manifest_source,
        f'"version" entry in {manifest_file}',
    )


def parse_web_manifest_version(manifest_source: str, manifest_file: str) -> str:
    """The manifest's `version` as the store reads it: parsed as JSON, so a
    file a rewrite broke fails here rather than at upload."""
    try:
        manifest = json.loads(manifest_source)
    except json.JSONDecodeError as error:
        raise ReleaseNotesError(f"{manifest_file} is not valid JSON: {error}") from error
    version = manifest.get("version") if isinstance(manifest, dict) else None
    if not isinstance(version, str):
        raise ReleaseNotesError(f"{manifest_file} has no string \"version\"")
    return version


def render_web_manifest(manifest_source: str, version: str, manifest_file: str) -> str:
    """Swap the version in the manifest text, keeping its formatting (a JSON
    dump would rewrite every line)."""
    return _replaced_value(
        _web_manifest_version_match(manifest_source, manifest_file), manifest_source, version
    )


# The Windows workspace is the desktop train's source of truth; the names stay.
parse_windows_version = parse_workspace_version
render_windows_cargo = render_workspace_cargo


def parse_android_version_name(gradle_source: str) -> str:
    return _sole_match(
        ANDROID_VERSION_NAME_PATTERN,
        gradle_source,
        f"versionName assignment in {ANDROID_GRADLE_FILE}",
    ).group("value")


def _android_version_code_match(gradle_source: str) -> re.Match[str]:
    return _sole_match(
        ANDROID_VERSION_CODE_PATTERN,
        gradle_source,
        f"literal versionCode assignment in {ANDROID_GRADLE_FILE}",
    )


def parse_android_version_code(gradle_source: str) -> int:
    return int(_android_version_code_match(gradle_source).group("value"))


@dataclass(frozen=True)
class IOSProjectVersions:
    """What the shipping targets' build-settings blocks declare today."""

    marketing_version: str
    build_number: str


def parse_ios_project_versions(project_source: str) -> IOSProjectVersions:
    """Read MARKETING_VERSION and CURRENT_PROJECT_VERSION off the shipping targets.

    Raises unless every shipping bundle identifier owns exactly the expected
    number of build-settings blocks and each of those blocks declares each
    setting exactly once — the shape both the checker and the writer rely on.
    """
    blocks = list(IOS_BUILD_SETTINGS_PATTERN.finditer(project_source))
    marketing_versions: list[str] = []
    build_numbers: list[str] = []
    for bundle_id, expected_count in IOS_SHIPPING_BLOCK_COUNTS.items():
        matching_blocks = [
            match
            for match in blocks
            if f"PRODUCT_BUNDLE_IDENTIFIER = {bundle_id};" in match.group("body")
        ]
        if len(matching_blocks) != expected_count:
            raise ReleaseNotesError(
                f"expected {expected_count} iOS build settings blocks for {bundle_id}; "
                f"found {len(matching_blocks)}",
            )
        for match in matching_blocks:
            body = match.group("body")
            marketing_versions.append(
                _sole_match(
                    _ios_setting_pattern("MARKETING_VERSION"),
                    body,
                    f"MARKETING_VERSION in a {bundle_id} build-settings block",
                ).group("value")
            )
            build_numbers.append(
                _sole_match(
                    _ios_setting_pattern("CURRENT_PROJECT_VERSION"),
                    body,
                    f"CURRENT_PROJECT_VERSION in a {bundle_id} build-settings block",
                ).group("value")
            )
    # The App Store treats the app and its keyboard extension as one upload, so
    # either setting differing between them is rejected at submission.
    distinct_marketing_versions = sorted(set(marketing_versions))
    if len(distinct_marketing_versions) != 1:
        raise ReleaseNotesError(
            f"iOS shipping targets declare different MARKETING_VERSION values: {distinct_marketing_versions}",
        )
    distinct_build_numbers = sorted(set(build_numbers))
    if len(distinct_build_numbers) != 1:
        raise ReleaseNotesError(
            f"iOS app and extension CURRENT_PROJECT_VERSION values differ: {distinct_build_numbers}",
        )
    return IOSProjectVersions(
        distinct_marketing_versions[0], distinct_build_numbers[0]
    )


def check_mobile_versions_in_sources(
    gradle_source: str,
    project_source: str,
    version: str,
) -> None:
    """Hold the two already-loaded mobile project files to one version.

    Taking sources rather than a repo root is what lets `set_project_versions`
    run the real gate over the rewrite it is about to make, instead of writing
    first and checking afterwards.
    """
    parse_android_version_code(gradle_source)
    android_version = parse_android_version_name(gradle_source)
    if android_version != version:
        raise ReleaseNotesError(
            f"Android versionName is {android_version}; expected {version}"
        )

    ios_versions = parse_ios_project_versions(project_source)
    if ios_versions.marketing_version != version:
        raise ReleaseNotesError(
            f"iOS MARKETING_VERSION is {ios_versions.marketing_version}; expected {version}",
        )


def check_desktop_versions_in_sources(
    macos_plist: dict,
    macos_plist_path: Path,
    cargo_sources: dict[str, str],
    manifest_sources: dict[str, str],
    version: str,
) -> None:
    """Hold the already-loaded desktop project files to one version."""
    check_macos_plist_values(macos_plist, version, macos_plist_path)
    for cargo_file in DESKTOP_CARGO_FILES:
        workspace_version = parse_workspace_version(cargo_sources[cargo_file], cargo_file)
        if workspace_version != version:
            raise ReleaseNotesError(
                f"{cargo_file} workspace version is {workspace_version}; expected {version}"
            )
    for manifest_file in WEB_MANIFEST_FILES:
        manifest_version = parse_web_manifest_version(manifest_sources[manifest_file], manifest_file)
        if manifest_version != version:
            raise ReleaseNotesError(
                f"{manifest_file} version is {manifest_version}; expected {version}"
            )


def check_project_versions(repo_root: Path, version: str, train: str) -> None:
    """Hold one train's project files to `version`; the other train is not read."""
    if train == "mobile":
        check_mobile_versions_in_sources(
            read_text_file(repo_root, ANDROID_GRADLE_FILE),
            read_text_file(repo_root, IOS_PROJECT_FILE),
            version,
        )
        return
    if train == "desktop":
        macos_plist_path, macos_plist = load_macos_plist(repo_root)
        check_desktop_versions_in_sources(
            macos_plist,
            macos_plist_path,
            {cargo_file: read_text_file(repo_root, cargo_file) for cargo_file in DESKTOP_CARGO_FILES},
            {manifest_file: read_text_file(repo_root, manifest_file) for manifest_file in WEB_MANIFEST_FILES},
            version,
        )
        return
    raise ReleaseNotesError(f"unknown release train {train!r}; expected one of {TRAIN_CHOICES}")


def macos_build_version(version: str) -> str:
    """The dotted-integer package version `MAJOR.MINOR.PATCH` derives into.

    Mirrors `macos/scripts/release-app.sh`, which enforces the same rule at
    package time. Duplicated rather than shelled out to because this gate runs
    before any macOS build exists.

    Takes a bare `MAJOR.MINOR.PATCH` — run `normalize_version` on anything that
    came from a caller.
    """
    match = VERSION_PATTERN.fullmatch(version)
    if match is None:
        raise ReleaseNotesError(
            f"version must use MAJOR.MINOR.PATCH: {version!r}",
        )
    major, minor, patch = (int(part) for part in match.group(1).split("."))
    for name, component in (("minor", minor), ("patch", patch)):
        if component > MAX_MACOS_VERSION_COMPONENT:
            raise ReleaseNotesError(
                f"{version}: {name} version {component} exceeds "
                f"{MAX_MACOS_VERSION_COMPONENT}; the macOS build version "
                f"MAJOR*10000 + MINOR*100 + PATCH would collide with another release",
            )
    return str(major * 10_000 + minor * 100 + patch)


def _plist_dictionary(raw_plist: bytes, path: Path) -> dict:
    """The plist's root dictionary, or a message naming what is wrong with it."""
    try:
        plist = plistlib.loads(raw_plist)
    except Exception as error:
        raise ReleaseNotesError(f"{path} is not a readable plist: {error}") from error

    # A plist root may be any property-list type; only a dictionary is an
    # Info.plist, and `.get` on a list would surface as an AttributeError.
    if not isinstance(plist, dict):
        raise ReleaseNotesError(
            f"{path} does not contain a dictionary at its root",
        )
    return plist


def load_macos_plist(repo_root: Path) -> tuple[Path, dict]:
    path = repo_root / MACOS_INFO_PLIST_FILE
    try:
        raw_plist = path.read_bytes()
    except FileNotFoundError as error:
        raise ReleaseNotesError(f"missing macOS Info.plist: {path}") from error
    except OSError as error:
        raise ReleaseNotesError(
            f"cannot read macOS Info.plist {path}: {error}",
        ) from error
    return path, _plist_dictionary(raw_plist, path)


def check_macos_version(repo_root: Path, version: str) -> None:
    """Hold `macos/App/Info.plist` to the desktop train's version.

    macOS and Windows ship one version number. macOS is released separately —
    its own script, its own GitHub release — so nothing else fails when its
    plist is left behind, and a stale `CFBundleVersion` is an Installer that
    silently refuses to upgrade.
    """
    path, plist = load_macos_plist(repo_root)
    check_macos_plist_values(plist, version, path)


def check_macos_plist_values(plist: dict, version: str, path: Path) -> None:
    short_version = plist.get("CFBundleShortVersionString")
    if short_version != version:
        actual = short_version if short_version is not None else "missing"
        raise ReleaseNotesError(
            f"macOS CFBundleShortVersionString is {actual}; expected {version}",
        )

    expected_build = macos_build_version(version)
    build_version = plist.get("CFBundleVersion")
    if build_version != expected_build:
        actual = build_version if build_version is not None else "missing"
        raise ReleaseNotesError(
            f"macOS CFBundleVersion is {actual}; expected {expected_build} "
            f"(MAJOR*10000 + MINOR*100 + PATCH of {version})",
        )


def render_android_gradle(gradle_source: str, version: str, version_code: int) -> str:
    gradle_source = _replaced_value(
        _android_version_code_match(gradle_source), gradle_source, str(version_code)
    )
    return _replaced_value(
        _sole_match(
            ANDROID_VERSION_NAME_PATTERN,
            gradle_source,
            f"versionName assignment in {ANDROID_GRADLE_FILE}",
        ),
        gradle_source,
        version,
    )


def render_ios_project(project_source: str, version: str) -> str:
    """Rewrite the shipping blocks' two version settings, every other byte kept.

    The test target's `MARKETING_VERSION = 1.0` is not a release version, so the
    rewrite is scoped by bundle identifier rather than applied to the file.
    """
    def rewrite_block(match: re.Match[str]) -> str:
        block = match.group(0)
        if not any(
            f"PRODUCT_BUNDLE_IDENTIFIER = {bundle_id};" in block
            for bundle_id in IOS_SHIPPING_BLOCK_COUNTS
        ):
            return block
        for name, value in (
            ("MARKETING_VERSION", version),
            ("CURRENT_PROJECT_VERSION", IOS_BUILD_NUMBER),
        ):
            block = _replaced_value(
                _sole_match(_ios_setting_pattern(name), block, name), block, value
            )
        return block

    return IOS_BUILD_SETTINGS_PATTERN.sub(rewrite_block, project_source)


def render_macos_plist(plist_source: str, version: str) -> str:
    """Swap both version values in the plist text.

    Text, not `plistlib.dump` or `PlistBuddy`: both rebuild the file and drop the
    hand-written XML comments, including the one above these very keys.
    """
    _require_xml_plist(plist_source)
    rendered = plist_source
    for key, value in (
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", macos_build_version(version)),
    ):
        rendered = _replaced_value(
            _sole_match(
                _plist_value_pattern(key),
                rendered,
                f"{key} entry in {MACOS_INFO_PLIST_FILE}",
            ),
            rendered,
            value,
        )
    return rendered


def _reject_downgrade(current_version: str, version: str) -> None:
    match = VERSION_PATTERN.fullmatch(current_version)
    if match is None:
        return
    current = tuple(int(part) for part in match.group(1).split("."))
    if tuple(int(part) for part in version.split(".")) < current:
        raise ReleaseNotesError(
            f"{version} is lower than the {current_version} already in the tree; "
            "stores refuse a version that goes backwards — pass --allow-downgrade "
            "if that is deliberate",
        )


def _write_atomically(path: Path, content: str) -> None:
    """Replace `path` in one step, keeping its permission bits.

    A temporary file is created 0600, and `os.replace` carries that mode onto the
    destination — so the mode has to be copied back before the swap, or every run
    would quietly turn the project files owner-only.
    """
    original_mode = stat.S_IMODE(path.stat().st_mode)
    handle = tempfile.NamedTemporaryFile(
        "w", encoding="utf-8", newline="", dir=path.parent, delete=False
    )
    try:
        with handle:
            handle.write(content)
        os.chmod(handle.name, original_mode)
        os.replace(handle.name, path)
    except OSError:
        Path(handle.name).unlink(missing_ok=True)
        raise


def _restore_files(originals: dict[Path, str], written: Iterable[Path]) -> list[Path]:
    """Put back what a failed run already wrote; name whatever could not be put back."""
    unrestored: list[Path] = []
    for path in written:
        try:
            _write_atomically(path, originals[path])
        except OSError:
            unrestored.append(path)
    return unrestored


def set_project_versions(
    repo_root: Path,
    version: str,
    train: str,
    allow_downgrade: bool = False,
    now_minutes: int | None = None,
) -> tuple[str, ...]:
    """Write `version` into one train's two project files, or into neither.

    Accepts `vMAJOR.MINOR.PATCH` or `MAJOR.MINOR.PATCH`; the desktop train
    takes only `YYYY.M.P` (`require_desktop_calver`). The rewritten contents
    are held to the same gate the release flow runs, before any real file is
    touched, so a version that gate would reject never reaches the tree. The
    other train's files are never read, let alone written.

    The mobile train also gets a new Android `versionCode` on every run, the
    same version included: `now_minutes` (epoch minutes, the clock by default),
    or one above the current code when the clock is not ahead of it.

    Two files cannot be replaced in one filesystem transaction. A write that
    fails part-way is rolled back; a rollback that also fails raises with the
    files it could not put back named in the message.
    """
    version = normalize_version(version)
    if train not in TRAIN_FILES:
        raise ReleaseNotesError(
            f"unknown release train {train!r}; expected one of {TRAIN_CHOICES}"
        )
    if train == "desktop":
        require_desktop_calver(version)

    sources = {
        relative_path: read_text_file(repo_root, relative_path)
        for relative_path in TRAIN_FILES[train]
    }

    if train == "mobile":
        current_android = parse_android_version_name(sources[ANDROID_GRADLE_FILE])
        current_ios = parse_ios_project_versions(sources[IOS_PROJECT_FILE])
        current_versions = (current_android, current_ios.marketing_version)
        current_code = parse_android_version_code(sources[ANDROID_GRADLE_FILE])
        if now_minutes is None:
            now_minutes = int(time.time() // 60)
        version_code = max(now_minutes, current_code + 1)
        candidates = {
            ANDROID_GRADLE_FILE: render_android_gradle(
                sources[ANDROID_GRADLE_FILE], version, version_code
            ),
            IOS_PROJECT_FILE: render_ios_project(sources[IOS_PROJECT_FILE], version),
        }
        changes = (
            f"Android: versionName {current_android} -> {version}, "
            f"versionCode {current_code} -> {version_code}",
            f"iOS: MARKETING_VERSION {current_ios.marketing_version} -> {version}, "
            f"CURRENT_PROJECT_VERSION {current_ios.build_number} -> {IOS_BUILD_NUMBER}",
        )
    else:
        plist_source = sources[MACOS_INFO_PLIST_FILE]
        _require_xml_plist(plist_source)
        current_macos = _plist_value(plist_source, "CFBundleShortVersionString")
        current_macos_build = _plist_value(plist_source, "CFBundleVersion")
        current_workspaces = {
            cargo_file: parse_workspace_version(sources[cargo_file], cargo_file)
            for cargo_file in DESKTOP_CARGO_FILES
        }
        current_manifests = {
            manifest_file: parse_web_manifest_version(sources[manifest_file], manifest_file)
            for manifest_file in WEB_MANIFEST_FILES
        }
        current_versions = (
            current_macos,
            *current_workspaces.values(),
            *current_manifests.values(),
        )
        candidates = {
            MACOS_INFO_PLIST_FILE: render_macos_plist(plist_source, version),
            **{
                cargo_file: render_workspace_cargo(sources[cargo_file], version, cargo_file)
                for cargo_file in DESKTOP_CARGO_FILES
            },
            **{
                manifest_file: render_web_manifest(sources[manifest_file], version, manifest_file)
                for manifest_file in WEB_MANIFEST_FILES
            },
        }
        changes = (
            f"macOS: CFBundleShortVersionString {current_macos} -> {version}, "
            f"CFBundleVersion {current_macos_build} -> {macos_build_version(version)}",
            *(
                f"{cargo_file}: workspace version {current} -> {version}"
                for cargo_file, current in current_workspaces.items()
            ),
            *(
                f"{manifest_file}: version {current} -> {version}"
                for manifest_file, current in current_manifests.items()
            ),
        )

    # A train's number never goes backwards: the stores refuse a lower mobile
    # version, and a lower desktop version is a macOS Installer that refuses
    # the upgrade (`CFBundleVersion` derives from it) plus a Windows dictionary
    # stamp that goes back in time.
    if not allow_downgrade:
        for current_version in current_versions:
            _reject_downgrade(current_version, version)

    # Validate before writing: the rewrite runs through the same gate the release
    # flow runs, so the real tree never holds a version that gate would reject.
    # Parsing the rendered plist here also proves the text edit kept it a plist.
    if train == "mobile":
        check_mobile_versions_in_sources(
            candidates[ANDROID_GRADLE_FILE], candidates[IOS_PROJECT_FILE], version
        )
    else:
        macos_plist_path = repo_root / MACOS_INFO_PLIST_FILE
        check_desktop_versions_in_sources(
            _plist_dictionary(
                candidates[MACOS_INFO_PLIST_FILE].encode("utf-8"), macos_plist_path
            ),
            macos_plist_path,
            {cargo_file: candidates[cargo_file] for cargo_file in DESKTOP_CARGO_FILES},
            {manifest_file: candidates[manifest_file] for manifest_file in WEB_MANIFEST_FILES},
            version,
        )

    originals = {repo_root / relative_path: content for relative_path, content in sources.items()}
    written: list[Path] = []
    try:
        for relative_path, content in candidates.items():
            path = repo_root / relative_path
            _write_atomically(path, content)
            written.append(path)
    except OSError as error:
        # Two files cannot be replaced in one filesystem transaction; restoring
        # what already landed is what keeps a failed run from leaving the train
        # split across two versions. Whatever stopped the write can stop the
        # restore too, so say which files that left behind rather than claim a
        # rollback that did not happen.
        unrestored = _restore_files(originals, written)
        outcome = (
            "restoring them failed too — "
            f"{', '.join(str(path.relative_to(repo_root)) for path in unrestored)} "
            f"still hold {version} and must be checked by hand"
            if unrestored
            else "the tree was restored"
        )
        raise ReleaseNotesError(
            f"could not write the project files: {error}; {outcome}",
        ) from error

    return changes


def _parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)

    def add_command(name: str, help_text: str) -> argparse.ArgumentParser:
        subparser = subparsers.add_parser(name, help=help_text)
        subparser.add_argument("--version", required=True)
        subparser.add_argument(
            "--repo-root", type=Path, default=Path(__file__).resolve().parents[1]
        )
        return subparser

    check_versions = add_command(
        "check-versions", "Check one release train's project versions"
    )
    set_versions = add_command(
        "set-versions", "Write the version into one release train's project files"
    )
    for train_command in (check_versions, set_versions):
        train_command.add_argument(
            "--train",
            choices=TRAIN_CHOICES,
            required=True,
            help="mobile = iOS + Android; desktop = macOS + Windows + Linux + ChromeOS + browser extension",
        )
    set_versions.add_argument(
        "--allow-downgrade",
        action="store_true",
        help="Permit a version lower than the one already in the tree",
    )
    return parser.parse_args()


def refresh_desktop_lockfiles(repo_root: Path) -> None:
    """Rewrite the desktop crates' member versions in each lockfile that pins them.

    `--workspace` leaves every third-party pin alone. Without it the release
    commit carries stale member versions, and the first hosted build rewrites
    the lockfile — which its "changed nothing tracked" check refuses.
    """
    for cargo_file in (*DESKTOP_CARGO_FILES, *DESKTOP_LINKED_CARGO_FILES):
        result = subprocess.run(
            ["cargo", "update", "--workspace", "--quiet", "--manifest-path", str(repo_root / cargo_file)],
            check=False,
        )
        if result.returncode != 0:
            raise ReleaseNotesError(f"cargo update --workspace failed for {cargo_file}")


def main() -> int:
    args = _parse_args()
    try:
        version = normalize_version(args.version)
        repo_root = args.repo_root.resolve()
        if args.command == "check-versions":
            check_project_versions(repo_root, version, args.train)
        else:
            for change in set_project_versions(
                repo_root, version, args.train, allow_downgrade=args.allow_downgrade
            ):
                print(change)
            if args.train == "desktop":
                refresh_desktop_lockfiles(repo_root)
    except ReleaseNotesError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
