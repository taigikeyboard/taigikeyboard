#!/usr/bin/env bash
# Run iOS simulator tests and fail if xcodebuild silently respawns the test
# host or DiagnosticReports records a new TaigiKeyboard*.ips crash report.
#
# Usage:
#   tools/ios-test.sh [xcodebuild args...]
#
# Defaults (added only when omitted by the caller):
#   -project <repo>/ios/TaigiKeyboard.xcodeproj
#   -scheme TaigiKeyboardTests
#   -destination "platform=iOS Simulator,name=${IOS_SIMULATOR:-iPhone 17}"
#   -parallel-testing-enabled NO
#   -resultBundlePath <temp dir>/result.xcresult
#   test
#
# Environment overrides:
#   IOS_SIMULATOR               Simulator device name (default: iPhone 17)
#   IOS_DIAGNOSTIC_REPORTS_DIR  Crash report directory (default: ~/Library/Logs/DiagnosticReports)
#   IOS_TEST_IPS_SETTLE_SECONDS Seconds to wait for ReportCrash to flush a new .ips file
#                               (default: 20; polling stops as soon as a matching report appears)
#   IOS_TEST_KEEP_RESULT_BUNDLE Set to 1 to always keep an auto-created .xcresult bundle,
#                               or 0 to always delete it (default: keep on failure, delete on pass)
#
# Keep Bash 3.2 compatible (macOS /bin/bash).

set -euo pipefail

usage() {
    cat <<'EOF'
Usage: tools/ios-test.sh [xcodebuild args...]

Runs xcodebuild with -parallel-testing-enabled NO and -resultBundlePath,
then inspects the xcresult action log for silent test-host respawns or Crash:
messages and checks DiagnosticReports for new TaigiKeyboard*.ips crash reports.

Environment variables:
  IOS_SIMULATOR               Simulator device name (default: iPhone 17)
  IOS_DIAGNOSTIC_REPORTS_DIR  Crash report directory (default: ~/Library/Logs/DiagnosticReports)
  IOS_TEST_IPS_SETTLE_SECONDS Seconds to poll for late .ips writes (default: 20)
  IOS_TEST_KEEP_RESULT_BUNDLE 1 = always keep auto-created .xcresult, 0 = always delete
                              (default: keep on failure, delete on pass)
EOF
}

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

has_project_or_workspace=0
has_scheme=0
has_destination=0
has_parallel_flag=0
has_action=0
result_bundle=""
result_bundle_is_temp=0
tmp_dir=""
snapshot_file=""

user_args=()

is_value_flag() {
    case "$1" in
        -project|-target|-workspace|-scheme|-destination|-destination-timeout|\
        -resultBundlePath|-resultBundleVersion|-derivedDataPath|\
        -configuration|-sdk|-arch|-jobs|-testPlan|\
        -parallel-testing-enabled|-parallel-testing-worker-count|\
        -maximum-concurrent-test-device-destinations|\
        -maximum-concurrent-test-simulator-destinations|\
        -maximum-parallel-testing-workers|-test-iterations|\
        -test-repetition-relaunch-enabled|-collect-test-diagnostics|\
        -test-timeouts-enabled|-enableCodeCoverage|\
        -enableAddressSanitizer|-enableThreadSanitizer|\
        -enableUndefinedBehaviorSanitizer|-enablePerformanceTestsDiagnostics|\
        -default-test-execution-time-allowance|\
        -maximum-test-execution-time-allowance|-xctestrun|-testProductsPath|\
        -clonedSourcePackagesDirPath|-packageCachePath|-xcconfig|-toolchain|\
        -scmProvider|-only-testing|-skip-testing|-only-test-configuration|\
        -skip-test-configuration|-testLanguage|-testRegion|\
        -resultStreamPath)
            return 0
            ;;
        *)
            return 1
            ;;
    esac
}

args=("$@")
i=0
while [[ $i -lt ${#args[@]} ]]; do
    arg="${args[$i]}"
    case "$arg" in
        -h|--help)
            usage
            exit 0
            ;;
        -project|-workspace)
            has_project_or_workspace=1
            user_args+=("$arg")
            if [[ $((i + 1)) -lt ${#args[@]} ]]; then
                i=$((i + 1))
                user_args+=("${args[$i]}")
            fi
            ;;
        -scheme)
            has_scheme=1
            user_args+=("$arg")
            if [[ $((i + 1)) -lt ${#args[@]} ]]; then
                i=$((i + 1))
                user_args+=("${args[$i]}")
            fi
            ;;
        -destination)
            has_destination=1
            user_args+=("$arg")
            if [[ $((i + 1)) -lt ${#args[@]} ]]; then
                i=$((i + 1))
                user_args+=("${args[$i]}")
            fi
            ;;
        -parallel-testing-enabled)
            if [[ $((i + 1)) -ge ${#args[@]} ]]; then
                echo "ios-test: -parallel-testing-enabled requires a value (only NO is allowed)" >&2
                exit 2
            fi
            i=$((i + 1))
            val="${args[$i]}"
            val_lower="$(printf '%s' "$val" | tr '[:upper:]' '[:lower:]')"
            if [[ "$val_lower" != "no" ]]; then
                echo "ios-test: -parallel-testing-enabled must be NO (got '$val'); parallel testing hides test-host crashes and respawns" >&2
                exit 2
            fi
            has_parallel_flag=1
            user_args+=("$arg" "$val")
            ;;
        -resultBundlePath)
            if [[ $((i + 1)) -ge ${#args[@]} ]]; then
                echo "ios-test: -resultBundlePath requires a path" >&2
                exit 2
            fi
            i=$((i + 1))
            result_bundle="${args[$i]}"
            result_bundle_is_temp=0
            user_args+=("$arg" "$result_bundle")
            ;;
        test|test-without-building)
            has_action=1
            user_args+=("$arg")
            ;;
        *)
            user_args+=("$arg")
            if is_value_flag "$arg" && [[ $((i + 1)) -lt ${#args[@]} ]]; then
                i=$((i + 1))
                user_args+=("${args[$i]}")
            fi
            ;;
    esac
    i=$((i + 1))
done

if [[ -n "${IOS_TEST_IPS_SETTLE_SECONDS:-}" ]]; then
    python3 -c '
import sys
try:
    v = float(sys.argv[1])
except ValueError:
    sys.exit(1)
if v < 0:
    sys.exit(1)
' "$IOS_TEST_IPS_SETTLE_SECONDS" || {
        echo "ios-test: IOS_TEST_IPS_SETTLE_SECONDS must be a non-negative number (got '$IOS_TEST_IPS_SETTLE_SECONDS')" >&2
        exit 2
    }
fi

wrapper_rc=1
cleanup() {
    if [[ -n "$snapshot_file" ]]; then
        rm -f "$snapshot_file"
    fi
    if [[ $result_bundle_is_temp -eq 1 && -n "$tmp_dir" ]]; then
        if [[ "${IOS_TEST_KEEP_RESULT_BUNDLE:-}" == "0" ]]; then
            rm -rf "$tmp_dir"
        elif [[ "${IOS_TEST_KEEP_RESULT_BUNDLE:-}" == "1" || $wrapper_rc -ne 0 ]]; then
            echo "ios-test: result bundle preserved at $result_bundle" >&2
        else
            rm -rf "$tmp_dir"
        fi
    fi
}
trap cleanup EXIT

cmd=(xcodebuild)
if [[ $has_project_or_workspace -eq 0 ]]; then
    cmd+=(-project "$REPO_ROOT/ios/TaigiKeyboard.xcodeproj")
fi
if [[ $has_scheme -eq 0 ]]; then
    cmd+=(-scheme TaigiKeyboardTests)
fi
if [[ $has_destination -eq 0 ]]; then
    cmd+=(-destination "platform=iOS Simulator,name=${IOS_SIMULATOR:-iPhone 17}")
fi
if [[ $has_parallel_flag -eq 0 ]]; then
    cmd+=(-parallel-testing-enabled NO)
fi
if [[ -z "$result_bundle" ]]; then
    tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/taigi-ios-test.XXXXXX")"
    result_bundle="$tmp_dir/result.xcresult"
    result_bundle_is_temp=1
    cmd+=(-resultBundlePath "$result_bundle")
fi
if [[ ${#user_args[@]} -gt 0 ]]; then
    cmd+=("${user_args[@]}")
fi
if [[ $has_action -eq 0 ]]; then
    cmd+=(test)
fi

reports_dir="${IOS_DIAGNOSTIC_REPORTS_DIR:-$HOME/Library/Logs/DiagnosticReports}"
snapshot_file="$(mktemp "${TMPDIR:-/tmp}/taigi-ios-test-ips.XXXXXX")"

python3 - "$reports_dir" "$snapshot_file" <<'EOF'
import fnmatch
import json
import os
import sys

reports_dir, snapshot_path = sys.argv[1], sys.argv[2]
names = []
if os.path.isdir(reports_dir):
    with os.scandir(reports_dir) as it:
        for entry in it:
            if fnmatch.fnmatchcase(entry.name, "TaigiKeyboard*.ips") and entry.is_file():
                names.append(entry.name)
with open(snapshot_path, "w", encoding="utf-8") as fh:
    json.dump(sorted(names), fh)
EOF

run_start_epoch="$(python3 -c 'import time; print(f"{time.time():.6f}")')"

set +e
"${cmd[@]}"
xcodebuild_rc=$?
set -e

set +e
python3 - "$result_bundle" "$xcodebuild_rc" "$reports_dir" "$snapshot_file" "${IOS_TEST_IPS_SETTLE_SECONDS:-}" "$run_start_epoch" <<'EOF'
from datetime import datetime
import fnmatch
import json
import os
import re
import subprocess
import sys
import time

result_bundle = sys.argv[1]
xcodebuild_rc = int(sys.argv[2])
reports_dir = sys.argv[3]
snapshot_path = sys.argv[4]
settle_env = sys.argv[5]
run_start_epoch = float(sys.argv[6])

with open(snapshot_path, "r", encoding="utf-8") as fh:
    before_ips = set(json.load(fh))

failures = []
details = []
pid_launches = []
worker_pids = []
all_pids = []
launch_sections = 0
crash_messages = []

pid_re = re.compile(r"^Process with pid (\d+) launched$")
worker_pid_re = re.compile(r"\((\d+)\)$")

def walk_action_log(node):
    global launch_sections
    if isinstance(node, dict):
        domain_type = node.get("domainType")
        if domain_type == "Xcode.IDEActivityLogDomainType.LaunchLog":
            subs = node.get("subsections")
            if isinstance(subs, list):
                launch_sections += len(subs)
        elif domain_type == "com.apple.dt.IDE.UnitTestLogSection.Worker":
            title = node.get("title")
            if isinstance(title, str):
                match = worker_pid_re.search(title)
                if match and match.group(1) not in worker_pids:
                    worker_pids.append(match.group(1))
        msgs = node.get("messages")
        if isinstance(msgs, list):
            for msg in msgs:
                if not isinstance(msg, dict):
                    continue
                # Read `title` only: each ActivityLogMessage repeats the same
                # text in `shortTitle`, so scanning both would double-count.
                title = msg.get("title")
                if not isinstance(title, str):
                    continue
                match = pid_re.match(title)
                if match:
                    pid_launches.append(match.group(1))
                if msg.get("type") == "test failure" and title.startswith("Crash:"):
                    crash_messages.append(title)
        subs = node.get("subsections")
        if isinstance(subs, list):
            for sub in subs:
                walk_action_log(sub)
        atts = node.get("attachments")
        if isinstance(atts, list):
            for att in atts:
                walk_action_log(att)
    elif isinstance(node, list):
        for item in node:
            walk_action_log(item)

if not os.path.exists(result_bundle):
    if xcodebuild_rc == 0:
        failures.append(
            f"result bundle missing after successful xcodebuild ({result_bundle}) — cannot verify test-host launches"
        )
else:
    proc = subprocess.run(
        ["xcrun", "xcresulttool", "get", "log", "--type", "action", "--compact", "--path", result_bundle],
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        failures.append(
            f"xcrun xcresulttool failed (exit {proc.returncode}) — cannot verify test-host launches"
        )
        err = (proc.stderr or proc.stdout).strip()
        if err:
            details.append(err)
    else:
        try:
            action_log = json.loads(proc.stdout)
        except json.JSONDecodeError as exc:
            failures.append(
                f"xcrun xcresulttool returned invalid JSON ({exc}) — cannot verify test-host launches"
            )
        else:
            walk_action_log(action_log)
            all_pids = list(dict.fromkeys(pid_launches + worker_pids))
            if len(pid_launches) > 1:
                failures.append(
                    f"test host respawned: recorded {len(pid_launches)} 'Process with pid ... launched' events (pids: {', '.join(pid_launches)})"
                )
            elif len(all_pids) > 1:
                failures.append(
                    f"test host respawned: observed {len(all_pids)} distinct test-host pids ({', '.join(all_pids)})"
                )
            if launch_sections > 1:
                failures.append(
                    f"test host launched {launch_sections} times in Launch actions (expected 1 with -parallel-testing-enabled NO)"
                )
            if crash_messages:
                failures.append(
                    f"xcresult action log recorded {len(crash_messages)} test-host crash failure(s)"
                )
                for msg in crash_messages:
                    details.append(f"  {msg}")
            # Xcode 27.2+ logs both a LaunchLog subsection and a "Process with pid
            # <pid> launched" notice; Xcode 26.6 (macos-26 CI) records the
            # LaunchLog subsection and puts the host PID on the Worker section
            # title ("TaigiKeyboard (<pid>)") without emitting the pid notice.
            if xcodebuild_rc == 0 and launch_sections == 0 and len(pid_launches) == 0:
                failures.append(
                    "no test-host launch recorded in xcresult action log (0 LaunchLog subsections and 0 'Process with pid ... launched' events)"
                )

def list_ips(directory):
    found = set()
    if os.path.isdir(directory):
        with os.scandir(directory) as it:
            for entry in it:
                if fnmatch.fnmatchcase(entry.name, "TaigiKeyboard*.ips") and entry.is_file():
                    found.add(entry.name)
    return found

if settle_env != "":
    settle_seconds = float(settle_env)
else:
    # Cold ReportCrash symbolication routinely takes 3–16s locally; polling
    # stops as soon as a matching report appears.
    settle_seconds = 20.0

def parse_ips(text):
    parts = text.split("\n", 1)
    header = json.loads(parts[0])
    if len(parts) < 2 or not parts[1].strip():
        raise ValueError("missing .ips JSON payload after header line")
    payload = json.loads(parts[1])
    if not isinstance(header, dict) or not isinstance(payload, dict):
        raise ValueError("expected JSON objects in .ips header and payload")
    return header, payload

def parse_capture_epoch(payload):
    raw = payload.get("captureTime")
    if not isinstance(raw, str):
        return None
    for fmt in ("%Y-%m-%d %H:%M:%S.%f %z", "%Y-%m-%d %H:%M:%S %z"):
        try:
            return datetime.strptime(raw.strip(), fmt).timestamp()
        except ValueError:
            continue
    return None

stale_ips = set()
matched_ips = []
parsed_cache = {}
deadline = time.monotonic() + settle_seconds
while True:
    candidates = sorted(list_ips(reports_dir) - before_ips - stale_ips)
    for name in candidates:
        if name in parsed_cache:
            continue
        path = os.path.join(reports_dir, name)
        try:
            with open(path, "r", encoding="utf-8", errors="replace") as fh:
                parsed = parse_ips(fh.read())
        except (OSError, ValueError, json.JSONDecodeError):
            # Leave uncategorized so a mid-write file is retried on the next poll
            # tick; anything still unparseable after deadline fails closed below.
            continue
        capture_epoch = parse_capture_epoch(parsed[1])
        if capture_epoch is not None and capture_epoch < run_start_epoch - 1.0:
            stale_ips.add(name)
            continue
        parsed_cache[name] = parsed
        matched_ips.append(name)
    if matched_ips or time.monotonic() >= deadline:
        break
    remaining = deadline - time.monotonic()
    time.sleep(min(0.25, max(0.0, remaining)))

# Include any remaining unparseable files (fail closed with raw preview).
for name in sorted(list_ips(reports_dir) - before_ips - stale_ips):
    if name not in matched_ips:
        matched_ips.append(name)
new_ips = sorted(matched_ips)

def format_ips(path, settle, cached=None):
    raw = ""
    last_err = None
    parsed = cached
    if parsed is None:
        attempts = 2 if settle > 0 else 1
        for attempt in range(attempts):
            try:
                with open(path, "r", encoding="utf-8", errors="replace") as fh:
                    raw = fh.read()
                parsed = parse_ips(raw)
                break
            except (OSError, ValueError, json.JSONDecodeError) as exc:
                last_err = exc
                if attempt + 1 < attempts:
                    time.sleep(0.25)
    if parsed is None:
        preview = "\n".join(raw.splitlines()[:30])
        out = [f"Crash report: {path} (unparseable .ips: {last_err})"]
        if preview:
            out.append(preview)
        return "\n".join(out)

    header, payload = parsed
    lines = [f"Crash report: {path}"]
    proc_name = payload.get("procName") or header.get("app_name") or "?"
    pid = payload.get("pid", "?")
    capture_time = payload.get("captureTime") or header.get("timestamp") or "?"
    lines.append(f"  Process: {proc_name} (pid {pid}), captureTime: {capture_time}")

    exc = payload.get("exception")
    if isinstance(exc, dict):
        exc_type = exc.get("type", "?")
        exc_sig = exc.get("signal")
        exc_str = f"{exc_type} / {exc_sig}" if exc_sig else str(exc_type)
        lines.append(f"  Exception: {exc_str}")

    term = payload.get("termination")
    if isinstance(term, dict):
        term_parts = []
        if term.get("indicator"):
            term_parts.append(str(term["indicator"]))
        if term.get("namespace"):
            term_parts.append(f"namespace={term['namespace']}")
        if term.get("code") is not None:
            term_parts.append(f"code={term['code']}")
        reasons = term.get("reasons")
        if isinstance(reasons, list) and reasons:
            term_parts.append("; ".join(str(r) for r in reasons))
        if term_parts:
            lines.append(f"  Termination: {', '.join(term_parts)}")

    threads = payload.get("threads")
    used_images = payload.get("usedImages")
    if not isinstance(threads, list):
        threads = []
    if not isinstance(used_images, list):
        used_images = []

    ft_idx = payload.get("faultingThread")
    thread = None
    if isinstance(ft_idx, int) and 0 <= ft_idx < len(threads):
        thread = threads[ft_idx]
    else:
        for idx, candidate in enumerate(threads):
            if isinstance(candidate, dict) and candidate.get("triggered") is True:
                ft_idx = idx
                thread = candidate
                break

    if isinstance(thread, dict):
        label = f"Faulting thread {ft_idx}"
        meta = [str(thread[k]) for k in ("name", "queue") if thread.get(k)]
        if meta:
            label += f" ({', '.join(meta)})"
        lines.append(f"  {label}:")
        frames = thread.get("frames")
        if isinstance(frames, list):
            for idx, frame in enumerate(frames[:20]):
                if not isinstance(frame, dict):
                    continue
                img_idx = frame.get("imageIndex")
                img_name = "?"
                if isinstance(img_idx, int) and 0 <= img_idx < len(used_images):
                    img = used_images[img_idx]
                    if isinstance(img, dict):
                        img_name = img.get("name") or os.path.basename(img.get("path", "")) or "?"
                sym = frame.get("symbol") or f"offset+{frame.get('imageOffset', '?')}"
                src = frame.get("sourceFile")
                src_line = frame.get("sourceLine")
                if src and src_line is not None:
                    loc = f" ({src}:{src_line})"
                elif src:
                    loc = f" ({src})"
                else:
                    loc = ""
                lines.append(f"    #{idx:2d} {img_name}: {sym}{loc}")

    return "\n".join(lines)

if new_ips:
    failures.append(f"new crash report(s) written: {', '.join(new_ips)}")
    for name in new_ips:
        details.append(
            format_ips(os.path.join(reports_dir, name), settle_seconds, cached=parsed_cache.get(name))
        )

if xcodebuild_rc == 0 and not failures:
    host_pid = all_pids[0] if all_pids else None
    pid_suffix = f" (pid {host_pid})" if host_pid else ""
    print(f"ios-test: OK — 1 test-host launch{pid_suffix}, 0 new crash reports")
    sys.exit(0)

if details:
    for block in details:
        print(block, file=sys.stderr)

summary_parts = []
if xcodebuild_rc != 0:
    summary_parts.append(f"xcodebuild exited {xcodebuild_rc}")
summary_parts.extend(failures)
print(f"ios-test: FAILED — {'; '.join(summary_parts)}", file=sys.stderr)
sys.exit(xcodebuild_rc if xcodebuild_rc != 0 else 1)
EOF
wrapper_rc=$?
set -e
exit "$wrapper_rc"
