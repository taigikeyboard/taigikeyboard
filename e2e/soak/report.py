"""The soak run's Markdown report, from run.py's summary: what was tested,
per target what ran and what the checks found, each failure with the steps
that led to it so it can be replayed by hand or with the same seed.
The skill turns this (plus report.json's resource series) into the Artifact page.
"""

from __future__ import annotations

import json
from collections import Counter
from pathlib import Path

REPRO_STEPS = 20
FINDINGS_SHOWN = 40


def describe_step(step: dict) -> str:
    kind = step["t"]
    if kind == "text":
        return repr(step["keys"])
    if kind == "key":
        return f"⇧{step['name']}" if step.get("shift") else step["name"]
    if kind == "chord":
        return "+".join([*step["mods"], step["key"]])
    if kind == "pause":
        return f"pause {step['ms']} ms"
    if kind == "settings":
        return "settings " + ", ".join(f"{k}={v}" for k, v in step["values"].items())
    if kind == "away":
        return f"switch {step['kind']} and back"
    if kind == "read":
        return f"read ({step['check'].get('kind')})"
    return kind


def repro(plan: dict, finding: dict) -> list[str]:
    segment = next((s for s in plan["segments"] if s["id"] == finding.get("segment")), None)
    if segment is None or finding.get("clause") is None:
        return []
    clause = segment["clauses"][finding["clause"]]
    steps = clause["steps"][: (finding.get("step") or len(clause["steps"]) - 1) + 1][-REPRO_STEPS:]
    combo = ", ".join(f"{k}={v}" for k, v in segment["combo"].items())
    return [
        f"  - settings: {combo}",
        f"  - clause: {clause.get('romanization', '(agent-written)')}" + (f" ({clause['hanji']})" if clause.get("hanji") else "")
        + f" — `{clause.get('source', 'extra segment')}`",
        f"  - edges: {', '.join(clause.get('edges', [])) or 'none'}",
        f"  - keys: {' · '.join(describe_step(s) for s in steps)}",
        f"  - shot: `shots/s{segment['id']}-c{finding['clause']}.png`",
    ]


def target_section(name: str, result: dict, judged: dict | None, run_dir: Path) -> list[str]:
    lines = [f"## {name}", ""]
    if "skipped" in result:
        return lines + [f"Skipped: {result['skipped']}", ""]
    if "aborted" in result:
        lines += [f"**Aborted:** {result['aborted']}", ""]
    for key, label in (("judge_error", "Checks failed to run"), ("cleanup_errors", "Driver cleanup errors"),
                       ("traceback", "Driver traceback")):
        if result.get(key):
            lines += [f"**{label}:** {result[key]}", ""]
    if result.get("left_clean") is False:
        lines += ["**The closing clean reinstall failed** — the VM may hold the soak's settings and learned words.", ""]
    done = result.get("done", {})
    lines += [f"Installed `{result.get('installed', '?')}` · {done.get('segments', 0)} segments, "
              f"{done.get('clauses', 0)} clauses, {done.get('keys', 0)} keys in {result.get('elapsed_s', '?')} s", ""]
    if not judged:
        return lines
    reads = judged["reads"]
    lines += [f"Reads: {reads['passed']}/{reads['reads']} passed", "", "| Check | Pass | Fail |", "|---|---|---|"]
    lines += [f"| {kind} | {t['pass']} | {t['fail']} |" for kind, t in sorted(reads["by_kind"].items())]
    lines += ["", "| Process | RSS MB (min / median / max) | CPU % (median / p95 / max) | PIDs |", "|---|---|---|---|"]
    for process, r in judged["resources"].items():
        rss, cpu = r["rss_mb"], r["cpu_pct"]
        lines.append(f"| {process} | {rss['min']:.0f} / {rss['median']:.0f} / {rss['max']:.0f} | "
                     f"{cpu['median']:.1f} / {cpu['p95']:.1f} / {cpu['max']:.1f} | {len(r['pids'])} |")
    findings = judged["findings"]
    severities = Counter(f["severity"] for f in findings)
    lines += ["", f"Findings: {severities.get('fail', 0)} fail, {severities.get('warn', 0)} warn "
              f"({', '.join(f'{k} ×{n}' for k, n in Counter(f['kind'] for f in findings).most_common())})", ""]
    plan_path = run_dir / name / "plan.json"
    plan = json.loads(plan_path.read_text(encoding="utf-8")) if plan_path.exists() else {"segments": []}
    ordered = sorted(findings, key=lambda f: f["severity"] != "fail")
    for finding in ordered[:FINDINGS_SHOWN]:
        lines.append(f"- **{finding['severity']} · {finding['kind']}** — {finding['detail']}")
        lines += repro(plan, finding)
    if len(ordered) > FINDINGS_SHOWN:
        lines.append(f"- … {len(ordered) - FINDINGS_SHOWN} more in report.json")
    return lines + [""]


def markdown(summary: dict, run_dir: Path) -> str:
    build = summary["build"]
    lines = [
        f"# Soak — {build['label']}",
        "",
        f"Commit `{build['commit'] if ' ' in build['commit'] else build['commit'][:9]}` · seed {summary['seed']} · {summary['minutes']} min of typing per target",
        "",
        "| Installer | sha256 |",
        "|---|---|",
        *[f"| {Path(f['path']).name} | `{f['sha256'][:16]}…` |" for f in build["files"].values()],
        "",
    ]
    for name, result in summary["targets"].items():
        lines += target_section(name, result, summary["judged"].get(name), run_dir)
    return "\n".join(lines)
