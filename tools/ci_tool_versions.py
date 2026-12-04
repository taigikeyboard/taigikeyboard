#!/usr/bin/env python3
"""Verify CI workflow/action tool versions match `mise.toml` (and `.gitleaks-scanned`).

Checks:
- `.github/actions/setup-protoc/action.yml` reads `protoc` from `mise.toml`,
  has a 64-hex SHA-256 for every CI platform (Linux/X64, Linux/ARM64,
  macOS/ARM64, Windows) with no stale entries, and fails closed on unknown
  versions.
- `.github/workflows/codegen-lint.yml` reads `swiftformat` from `mise.toml`,
  has no hardcoded `SWIFTFORMAT_VERSION`, has a fail-closed SHA-256 table for
  the pinned version, and has no stale entries.
- `.github/workflows/secret-scan.yml` reads `gitleaks` from `mise.toml`, has no
  hardcoded `GITLEAKS_VERSION`, has a fail-closed SHA-256 table for the pinned
  version, and matches `.gitleaks-scanned`.
- Every `actions/setup-node` step under `.github/` matches `mise.toml`'s `node`.
- Every `jdx/mise-action` step under `.github/` passes `install_args` naming
  only keys present in `mise.toml` (so CI never installs macOS-only tools such
  as `protoc-gen-swift` on Linux), with no inline `@version` overrides.

Usage: python3 tools/ci_tool_versions.py   (exit 1 lists every drift)
"""

from __future__ import annotations

import re
import sys
import tomllib
from collections.abc import Iterable, Iterator
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

PROTOC_PLATFORMS = ("Linux/X64", "Linux/ARM64", "macOS/ARM64")
PLAIN_LINE_PINS = ("protoc", "swiftformat", "gitleaks")
SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
BLOCK_SCALAR_START_RE = re.compile(
    r"^(\s*(?:-\s+)?)[^#\s][^:]*:\s*[|>][+0-9-]*\s*(?:#.*)?$"
)
LIST_ITEM_RE = re.compile(r"^(\s*)-(\s+(.*))?$")
KEY_LINE_RE = re.compile(r"^(\s*)([^#\s][^:]*?)\s*:\s*(.*)$")


def load_mise_tools(path: Path) -> dict[str, str]:
    """Return tool-name -> pinned version string from `[tools]` in `mise.toml`."""
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    raw_tools = data.get("tools")
    if not isinstance(raw_tools, dict):
        raise ValueError(f"{path}: missing [tools] table")
    tools: dict[str, str] = {}
    for name, spec in raw_tools.items():
        if isinstance(spec, str):
            tools[name] = spec
        elif isinstance(spec, dict) and isinstance(spec.get("version"), str):
            tools[name] = spec["version"]
        else:
            raise ValueError(f"{path}: unsupported [tools] entry for {name!r}: {spec!r}")
    return tools


def _require_tool(tools: dict[str, str], name: str, failures: list[str]) -> str | None:
    version = tools.get(name)
    if not version:
        failures.append(f"mise.toml: missing `[tools]` pin for {name!r}")
        return None
    return version


def check_plain_mise_pins(
    mise_text: str, tools: dict[str, str], names: Iterable[str] = PLAIN_LINE_PINS
) -> list[str]:
    """Require plain `name = "version"` lines where CI reads `mise.toml` with sed / Select-String."""
    failures: list[str] = []
    for name in names:
        version = tools.get(name)
        if not version:
            continue
        matches = re.findall(
            rf'(?m)^{re.escape(name)} = "{re.escape(version)}"$', mise_text
        )
        if len(matches) != 1:
            failures.append(
                f'mise.toml: `{name}` must be a plain `{name} = "{version}"` line '
                "(no inline table, single quotes, or trailing comment) so CI `sed` / `Select-String` steps can parse it"
            )
    return failures


def _parse_case_digest_arms(
    body: str,
    *,
    rel_path: str,
    block_label: str,
    arm_re: re.Pattern[str],
) -> tuple[list[tuple[str, ...]], bool, list[str]]:
    """Parse `<arm>) ... sha=<64-hex> ;;` lines and check for a fail-closed `*)` arm."""
    arms: list[tuple[str, ...]] = []
    has_default = False
    failures: list[str] = []
    for raw_line in body.splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        if re.match(r"^\*\)\s+.*\bexit\s+[1-9]\d*\b.*;;\s*$", line):
            has_default = True
            continue
        match = arm_re.match(line)
        if not match:
            failures.append(
                f"{rel_path}: unrecognized or invalid entry in {block_label}: {line}"
            )
            continue
        arms.append(match.groups())
    if not has_default:
        failures.append(
            f"{rel_path}: {block_label} is missing a fail-closed `*) ... exit 1 ;;` branch"
        )
    return arms, has_default, failures


def check_protoc_action(action_text: str, expected_version: str) -> list[str]:
    """Verify `.github/actions/setup-protoc/action.yml` matches `expected_version`."""
    rel_path = ".github/actions/setup-protoc/action.yml"
    failures: list[str] = []

    if re.search(r"(?m)^\s*PROTOC_VERSION\s*:", action_text):
        failures.append(f"{rel_path}: hardcodes PROTOC_VERSION instead of reading mise.toml")
    if not re.search(r'sed\s+[^\n]*\^protoc\s*=\s*"[^\n]*mise\.toml', action_text):
        failures.append(f"{rel_path}: Linux/macOS step does not read `protoc` from mise.toml")
    if not re.search(
        r'Select-String\s+[^\n]*mise\.toml[^\n]*\^protoc\s*=\s*"', action_text
    ):
        failures.append(f"{rel_path}: Windows step does not read `protoc` from mise.toml")

    case_blocks = re.findall(
        r'(?ms)^\s*case\s+"\$version/\$RUNNER_OS/\$RUNNER_ARCH"\s+in\s*\n(.*?)^\s*esac\b',
        action_text,
    )
    if len(case_blocks) != 1:
        failures.append(
            f"{rel_path}: expected 1 `case \"$version/$RUNNER_OS/$RUNNER_ARCH\"` block, found {len(case_blocks)}"
        )
    else:
        arms, _, arm_failures = _parse_case_digest_arms(
            case_blocks[0],
            rel_path=rel_path,
            block_label='case "$version/$RUNNER_OS/$RUNNER_ARCH"',
            arm_re=re.compile(
                r"^([^/\s]+)/([^)\s]+)\)\s+asset=[^;\s]+;\s+sha=([0-9a-f]{64})\s*;;$"
            ),
        )
        failures.extend(arm_failures)
        seen_platforms: set[str] = set()
        stale_versions: set[str] = set()
        for ver, platform, _sha in arms:
            if ver != expected_version:
                stale_versions.add(ver)
            else:
                seen_platforms.add(platform)
        for ver in sorted(stale_versions):
            failures.append(
                f"{rel_path}: stale protoc digest entry for {ver!r} (mise.toml pins {expected_version!r})"
            )
        missing = sorted(set(PROTOC_PLATFORMS) - seen_platforms)
        if missing:
            failures.append(
                f"{rel_path}: missing protoc {expected_version!r} digest(s) for {', '.join(missing)}"
            )
        extra = sorted(seen_platforms - set(PROTOC_PLATFORMS))
        if extra:
            failures.append(
                f"{rel_path}: unexpected protoc platform(s) {', '.join(extra)}"
            )

    win_matches = re.findall(
        r"(?s)\$sha\s*=\s*@\{(.*?)\}\[\$version\]", action_text
    )
    if len(win_matches) != 1:
        failures.append(
            f"{rel_path}: expected 1 Windows `$sha = @{{ ... }}[$version]` table, found {len(win_matches)}"
        )
    else:
        body = win_matches[0]
        entry_re = re.compile(r"(['\"])([^'\"]+)\1\s*=\s*(['\"])([^'\"]+)\3")
        win_versions: dict[str, str] = {}
        remainder = body
        for match in entry_re.finditer(body):
            ver, digest = match.group(2), match.group(4)
            win_versions[ver] = digest
            if not SHA256_RE.match(digest):
                failures.append(
                    f"{rel_path}: invalid Windows SHA-256 for protoc {ver!r}: {digest!r}"
                )
        remainder = entry_re.sub("", remainder)
        for raw_line in remainder.splitlines():
            stripped = raw_line.strip().rstrip(";").strip()
            if stripped and not stripped.startswith("#"):
                failures.append(
                    f"{rel_path}: unrecognized token in Windows $sha table: {stripped}"
                )
        if expected_version not in win_versions:
            failures.append(
                f"{rel_path}: missing Windows protoc digest for {expected_version!r}"
            )
        for ver in sorted(set(win_versions) - {expected_version}):
            failures.append(
                f"{rel_path}: stale Windows protoc digest entry for {ver!r} (mise.toml pins {expected_version!r})"
            )
    if not re.search(r"if\s*\(\s*-not\s+\$sha\s*\)\s*\{\s*throw\b", action_text):
        failures.append(f"{rel_path}: Windows step is missing `if (-not $sha) {{ throw ... }}` guard")

    return failures


def check_digest_case_workflow(
    workflow_text: str,
    *,
    rel_path: str,
    tool: str,
    expected_version: str,
    forbidden_env: str,
) -> list[str]:
    """Verify a curl+sha256sum workflow reads `tool` from `mise.toml` with a digest table."""
    failures: list[str] = []

    if re.search(rf"(?m)^\s*{re.escape(forbidden_env)}\s*:", workflow_text):
        failures.append(
            f"{rel_path}: hardcodes {forbidden_env} instead of reading `{tool}` from mise.toml"
        )
    if not re.search(
        rf'sed\s+[^\n]*\^{re.escape(tool)}\s*=\s*"[^\n]*mise\.toml', workflow_text
    ):
        failures.append(f"{rel_path}: does not read `{tool}` from mise.toml")

    case_blocks = re.findall(
        r'(?ms)^\s*case\s+"\$version"\s+in\s*\n(.*?)^\s*esac\b',
        workflow_text,
    )
    if len(case_blocks) != 1:
        failures.append(
            f"{rel_path}: expected 1 `case \"$version\"` digest block for `{tool}`, found {len(case_blocks)}"
        )
        return failures

    arms, _, arm_failures = _parse_case_digest_arms(
        case_blocks[0],
        rel_path=rel_path,
        block_label=f"`{tool}` digest table",
        arm_re=re.compile(r"^([^\s)]+)\)\s+sha=([0-9a-f]{64})\s*;;$"),
    )
    failures.extend(arm_failures)
    versions = {ver for ver, _sha in arms}
    if expected_version not in versions:
        failures.append(
            f"{rel_path}: missing {tool} digest for {expected_version!r} (mise.toml pin)"
        )
    for ver in sorted(versions - {expected_version}):
        failures.append(
            f"{rel_path}: stale {tool} digest entry for {ver!r} (mise.toml pins {expected_version!r})"
        )
    return failures


def check_gitleaks_baseline(baseline_text: str, expected_version: str) -> list[str]:
    """Verify `.gitleaks-scanned` records `expected_version`."""
    matches = re.findall(r"(?m)^gitleaks=(.+)$", baseline_text)
    if len(matches) != 1:
        return [
            f".gitleaks-scanned: expected 1 `gitleaks=` line, found {len(matches)}"
        ]
    recorded = matches[0].strip()
    if recorded != expected_version:
        return [
            f".gitleaks-scanned: records gitleaks={recorded!r}, but mise.toml pins {expected_version!r}"
        ]
    return []


def _line_indent(line: str) -> int:
    return len(line) - len(line.lstrip(" "))


def iter_yaml_steps(yaml_text: str) -> Iterator[tuple[int, list[tuple[int, str]]]]:
    """Yield `(start_line_no, [(line_no, text), ...])` for each YAML list item containing `uses:`."""
    lines = yaml_text.splitlines()
    block_indent: int | None = None
    current_indent: int | None = None
    current_lines: list[tuple[int, str]] = []

    def emit_if_uses() -> tuple[int, list[tuple[int, str]]] | None:
        if not current_lines:
            return None
        if any(
            re.match(r"^\s*(?:-\s+)?uses\s*:", text) for _, text in current_lines
        ):
            return (current_lines[0][0], current_lines)
        return None

    for lineno, line in enumerate(lines, start=1):
        stripped = line.strip()
        if block_indent is not None:
            if not stripped or _line_indent(line) > block_indent:
                if current_lines:
                    current_lines.append((lineno, line))
                continue
            block_indent = None

        if not stripped or stripped.startswith("#"):
            if current_lines:
                current_lines.append((lineno, line))
            continue

        indent = _line_indent(line)
        list_match = LIST_ITEM_RE.match(line)
        if list_match:
            item_indent = len(list_match.group(1))
            if current_indent is not None and item_indent <= current_indent:
                item = emit_if_uses()
                if item is not None:
                    yield item
                current_lines = []
                current_indent = None
            if current_indent is None:
                current_indent = item_indent
                current_lines = [(lineno, line)]
            else:
                current_lines.append((lineno, line))
        elif current_indent is not None:
            if indent <= current_indent:
                item = emit_if_uses()
                if item is not None:
                    yield item
                current_lines = []
                current_indent = None
            else:
                current_lines.append((lineno, line))

        block_match = BLOCK_SCALAR_START_RE.match(line)
        if block_match:
            block_indent = len(block_match.group(1))

    item = emit_if_uses()
    if item is not None:
        yield item


def _strip_yaml_scalar(raw: str) -> str:
    value = raw.strip()
    if value.startswith("'") and "'" in value[1:]:
        return value[1 : value.index("'", 1)]
    if value.startswith('"') and '"' in value[1:]:
        return value[1 : value.index('"', 1)]
    return re.sub(r"\s+#.*$", "", value).strip()


def _extract_step_uses_and_with(
    step_lines: list[tuple[int, str]],
) -> tuple[str | None, dict[str, str]]:
    """Extract `uses` target and `with` key -> scalar value from one YAML step."""
    first_lineno, first_line = step_lines[0]
    first_match = LIST_ITEM_RE.match(first_line)
    assert first_match is not None
    dash_indent = len(first_match.group(1))
    first_rest = first_match.group(3)
    if first_rest is not None:
        step_key_indent = len(first_line) - len(first_rest)
        normalized: list[tuple[int, str]] = [
            (first_lineno, (" " * step_key_indent) + first_rest),
            *step_lines[1:],
        ]
    else:
        step_key_indent = None
        for _, line in step_lines[1:]:
            s = line.strip()
            if s and not s.startswith("#") and _line_indent(line) > dash_indent:
                step_key_indent = _line_indent(line)
                break
        if step_key_indent is None:
            return None, {}
        normalized = step_lines[1:]

    uses_value: str | None = None
    with_entries: dict[str, str] = {}
    in_with = False
    with_key_indent: int | None = None
    collecting_key: str | None = None
    collecting_parts: list[str] = []

    def flush_collected() -> None:
        nonlocal collecting_key, collecting_parts
        if collecting_key is not None:
            with_entries[collecting_key] = " ".join(collecting_parts).strip()
            collecting_key = None
            collecting_parts = []

    for _, line in normalized:
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        indent = _line_indent(line)

        if collecting_key is not None and with_key_indent is not None:
            if indent > with_key_indent:
                collecting_parts.append(_strip_yaml_scalar(stripped))
                continue
            flush_collected()

        if indent == step_key_indent:
            in_with = False
            with_key_indent = None
            key_match = KEY_LINE_RE.match(line)
            if not key_match:
                continue
            key, rest = key_match.group(2), key_match.group(3)
            if key == "uses":
                uses_value = _strip_yaml_scalar(rest)
            elif key == "with":
                in_with = True
            continue

        if in_with and indent > step_key_indent:
            if with_key_indent is None:
                with_key_indent = indent
            if indent == with_key_indent:
                key_match = KEY_LINE_RE.match(line)
                if not key_match:
                    continue
                key, rest = key_match.group(2), key_match.group(3)
                rest_stripped = rest.strip()
                if re.match(r"^[|>][+0-9-]*\s*(?:#.*)?$", rest_stripped):
                    collecting_key = key
                    collecting_parts = []
                else:
                    collecting_key = key
                    scalar = _strip_yaml_scalar(rest_stripped)
                    collecting_parts = [scalar] if scalar else []

    flush_collected()
    return uses_value, with_entries


def check_workflow_actions(
    yaml_text: str,
    *,
    rel_path: str,
    expected_node: str,
    mise_tools: dict[str, str],
) -> list[str]:
    """Verify `actions/setup-node` and `jdx/mise-action` steps in one YAML file."""
    failures: list[str] = []
    for start_line, step_lines in iter_yaml_steps(yaml_text):
        uses, with_entries = _extract_step_uses_and_with(step_lines)
        if not uses:
            continue
        action_name = uses.split("@", 1)[0]
        if action_name == "actions/setup-node":
            node_version = with_entries.get("node-version")
            if not node_version:
                failures.append(
                    f"{rel_path}:{start_line}: actions/setup-node is missing `node-version`"
                )
            elif node_version != expected_node:
                failures.append(
                    f"{rel_path}:{start_line}: actions/setup-node uses node-version={node_version!r}, expected {expected_node!r} (mise.toml)"
                )
        elif action_name == "jdx/mise-action":
            install_args = with_entries.get("install_args", "").strip()
            if not install_args:
                failures.append(
                    f"{rel_path}:{start_line}: jdx/mise-action must set `install_args` so CI installs only job-scoped tools"
                )
                continue
            for token in install_args.split():
                if token.startswith("-"):
                    continue
                if "@" in token:
                    failures.append(
                        f"{rel_path}:{start_line}: jdx/mise-action install_args {token!r} must not override mise.toml with `@version`"
                    )
                    continue
                if token not in mise_tools:
                    failures.append(
                        f"{rel_path}:{start_line}: jdx/mise-action install_args {token!r} is not pinned in mise.toml"
                    )
    return failures


def check_repo(root: Path = ROOT) -> list[str]:
    """Run all CI/mise tool-version checks against `root`."""
    mise_path = root / "mise.toml"
    mise_text = mise_path.read_text(encoding="utf-8")
    tools = load_mise_tools(mise_path)
    failures: list[str] = []
    failures.extend(check_plain_mise_pins(mise_text, tools))

    protoc_ver = _require_tool(tools, "protoc", failures)
    if protoc_ver:
        failures.extend(
            check_protoc_action(
                (root / ".github/actions/setup-protoc/action.yml").read_text(
                    encoding="utf-8"
                ),
                protoc_ver,
            )
        )

    swiftformat_ver = _require_tool(tools, "swiftformat", failures)
    if swiftformat_ver:
        failures.extend(
            check_digest_case_workflow(
                (root / ".github/workflows/codegen-lint.yml").read_text(
                    encoding="utf-8"
                ),
                rel_path=".github/workflows/codegen-lint.yml",
                tool="swiftformat",
                expected_version=swiftformat_ver,
                forbidden_env="SWIFTFORMAT_VERSION",
            )
        )

    gitleaks_ver = _require_tool(tools, "gitleaks", failures)
    if gitleaks_ver:
        failures.extend(
            check_digest_case_workflow(
                (root / ".github/workflows/secret-scan.yml").read_text(
                    encoding="utf-8"
                ),
                rel_path=".github/workflows/secret-scan.yml",
                tool="gitleaks",
                expected_version=gitleaks_ver,
                forbidden_env="GITLEAKS_VERSION",
            )
        )
        failures.extend(
            check_gitleaks_baseline(
                (root / ".gitleaks-scanned").read_text(encoding="utf-8"),
                gitleaks_ver,
            )
        )

    node_ver = _require_tool(tools, "node", failures)
    if node_ver:
        yaml_files = sorted((root / ".github/workflows").glob("*.yml")) + sorted(
            (root / ".github/actions").glob("*/action.yml")
        )
        for path in yaml_files:
            rel_path = path.relative_to(root).as_posix()
            failures.extend(
                check_workflow_actions(
                    path.read_text(encoding="utf-8"),
                    rel_path=rel_path,
                    expected_node=node_ver,
                    mise_tools=tools,
                )
            )

    return failures


def main() -> int:
    try:
        failures = check_repo(ROOT)
    except (OSError, ValueError, tomllib.TOMLDecodeError) as error:
        print(f"ci-tool-versions: {error}", file=sys.stderr)
        return 1
    if not failures:
        workflow_count = len(list((ROOT / ".github/workflows").glob("*.yml")))
        action_count = len(list((ROOT / ".github/actions").glob("*/action.yml")))
        print(
            f"✓ CI tool pins match mise.toml ({workflow_count} workflows, {action_count} actions, .gitleaks-scanned)"
        )
        return 0
    print("\n".join(failures), file=sys.stderr)
    print(
        "ci-tool-versions: keep mise.toml as the single source of truth — update the workflow/action digest table, .gitleaks-scanned, or actions/setup-node pin to match mise.toml.",
        file=sys.stderr,
    )
    return 1


if __name__ == "__main__":
    sys.exit(main())
