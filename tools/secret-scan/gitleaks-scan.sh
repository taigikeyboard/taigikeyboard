#!/usr/bin/env bash
# The one place that decides what a credential scan covers and how its result is
# read. `make scan-branch`, `make scan-secrets`, `make scan-secrets-full` and
# .github/workflows/secret-scan.yml all go through here, so the local gate and the CI
# gate cannot drift apart — they did once already, when only one of the two
# carried --exit-code 2.
#
#   gitleaks-scan.sh                  everything .gitleaks-scanned does not cover
#   gitleaks-scan.sh <base>..<head>   one range, for a pull request or a push
#   gitleaks-scan.sh --branch         the live branch (jj mutable() & ::@ or Git base..HEAD + staged)
#   gitleaks-scan.sh --full           the whole history, to re-baseline
#   gitleaks-scan.sh --staged         what is staged right now, for the commit hook
#
# Exit 0 clean, 1 anything else. Under GitHub Actions the messages are emitted as
# workflow annotations.
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

readonly BASELINE_FILE=.gitleaks-scanned

# Passing --log-opts at all replaces gitleaks' own defaults, so what it would have
# used has to be restated. --diff-filter=tuxdb drops deletions, type changes and
# unmerged entries, whose content is already covered by the commit that introduced
# it. --diff-merges=first-parent is added on top: `git log -p` prints no patch for
# a merge commit at all, so a credential added while resolving a conflict — one
# that exists in neither parent — is otherwise invisible. Not --first-parent,
# which would also stop the walk from entering the merged branch.
readonly LOG_OPTS_COMMON="--diff-filter=tuxdb --diff-merges=first-parent"
# Whole-repository scans retain all refs (including CI pull-request refs and
# worktree HEADs), except local Jujutsu, T3 Code and Codex snapshot refs. Those
# keep abandoned edits alive; published history remains covered through its refs.
# --exclude must precede --all. Keep these options off range scans, where --all
# would widen A..B back to everything.
readonly LOG_OPTS_ALL_REFS="--full-history --exclude=refs/jj/* --exclude=refs/t3/* --exclude=refs/codex/* --all"

cd "$(git rev-parse --show-toplevel)" || exit 1
source "$SCRIPT_DIR/vcs-helpers.sh"

if [ -f "$SCRIPT_DIR/../mise-path-prefix.sh" ]; then
  PATH="$(sh "$SCRIPT_DIR/../mise-path-prefix.sh")$PATH"
fi

fail() {
  if [ -n "${GITHUB_ACTIONS:-}" ]; then printf '::error::%s\n' "$@" >&2; else printf '%s\n' "$@" >&2; fi
  exit 1
}

note() {
  if [ -n "${GITHUB_ACTIONS:-}" ]; then printf '::warning::%s\n' "$1" >&2; else printf '%s\n' "$1" >&2; fi
}

baseline() { sed -n "s/^$1=//p" "$BASELINE_FILE"; }

# The recorded scan vouches for the history behind the watermark under one
# gitleaks version's rules. Running a different one and still skipping that
# history would present the old rules' verdict as the new rules' verdict.
require_recorded_version() {
  local recorded actual
  recorded=$(baseline gitleaks)
  actual=$(gitleaks version 2>/dev/null)
  [ "$recorded" = "$actual" ] && return 0
  fail "$BASELINE_FILE records gitleaks $recorded, but $actual is installed." \
       "The recorded scan cannot vouch for another version's rules." \
       "Re-baseline with \`make scan-secrets-full\`, or install gitleaks $recorded."
}

# gitleaks reports a finding and its own errors both as 1 by default. --exit-code 2
# separates them, so a broken config cannot read as a pass and a finding cannot
# read as a crash.
run() {
  local status=0
  gitleaks git --no-banner --redact -v --exit-code 2 "$@" || status=$?
  case "$status" in
    0) echo "No findings." ;;
    2) fail "gitleaks found a credential. Rotate it, then remove it from the branch." ;;
    *) fail "gitleaks failed to run (exit $status) — nothing was scanned." ;;
  esac
}

scan_log() { run --log-opts="$LOG_OPTS_COMMON $*"; }

command -v gitleaks >/dev/null 2>&1 || fail "gitleaks is not installed: mise install"
[ -f "$BASELINE_FILE" ] || fail "$BASELINE_FILE is missing — it records what has already been scanned."

case "${1:---incremental}" in
  --full)
    echo "Scanning the whole history"
    if is_jj_workspace; then
      jj_at=$(jj_snapshot_at) || fail "cannot snapshot jj working copy (@)"
      scan_log "$LOG_OPTS_ALL_REFS" "$jj_at"
    else
      scan_log "$LOG_OPTS_ALL_REFS"
    fi
    cat <<MSG

✓ full history clean. Re-baseline $BASELINE_FILE with:
    commit=$(git rev-parse HEAD)
    date=$(date +%F)
    gitleaks=$(gitleaks version)
MSG
    ;;
  --staged)
    # No baseline check: this reads the index, not history, so nothing the
    # watermark vouches for is being skipped.
    run --staged --log-level warn
    ;;
  --incremental)
    require_recorded_version
    watermark=$(baseline commit)
    git cat-file -e "$watermark^{commit}" 2>/dev/null \
      || fail "$BASELINE_FILE names $watermark, which is not in this repository." \
              "History was rewritten, or the file is stale — re-baseline with \`make scan-secrets-full\`."
    if is_jj_workspace; then
      jj_at=$(jj_snapshot_at) || fail "cannot snapshot jj working copy (@)"
      echo "Scanning everything not reachable from $watermark (scanned clean $(baseline date)), including jj @ (${jj_at:0:7})"
      scan_log "$LOG_OPTS_ALL_REFS" "$jj_at" "--not $watermark"
    else
      echo "Scanning everything not reachable from $watermark (scanned clean $(baseline date))"
      scan_log "$LOG_OPTS_ALL_REFS" "--not $watermark"
    fi
    ;;
  --branch)
    require_recorded_version
    if is_jj_workspace; then
      jj_at=$(jj_snapshot_at) || fail "cannot snapshot jj working copy (@)"
      heads_raw=$(jj_mutable_heads) || fail "cannot resolve jj mutable() & ::@"
      mutable_heads=()
      if [ -n "$heads_raw" ]; then
        while IFS= read -r line; do
          [ -n "$line" ] || continue
          mutable_heads+=("$line")
        done <<<"$heads_raw"
      fi
      if [ "${#mutable_heads[@]}" -eq 0 ]; then
        echo "No mutable jj commits on @ (${jj_at:0:7}); skipping history scan."
      else
        bases_raw=$(jj_mutable_bases) || fail "cannot resolve jj mutable base commits"
        mutable_bases=()
        if [ -n "$bases_raw" ]; then
          while IFS= read -r line; do
            [ -n "$line" ] || continue
            mutable_bases+=("$line")
          done <<<"$bases_raw"
        fi
        if [ "${#mutable_bases[@]}" -eq 0 ]; then
          echo "Scanning jj mutable() & ::@ (to ${jj_at:0:7})"
          scan_log "${mutable_heads[@]}"
        elif [ "${#mutable_heads[@]}" -eq 1 ] && [ "${#mutable_bases[@]}" -eq 1 ]; then
          head_sha="${mutable_heads[0]}"
          base_sha="${mutable_bases[0]}"
          echo "Scanning jj mutable() & ::@ (${base_sha:0:7}..${head_sha:0:7})"
          scan_log "$base_sha..$head_sha"
        else
          echo "Scanning jj mutable() & ::@ (to ${jj_at:0:7})"
          scan_log "${mutable_heads[@]}" "--not" "${mutable_bases[@]}"
        fi
      fi
    else
      if git rev-parse --verify --quiet HEAD >/dev/null 2>&1; then
        base=$(resolve_git_branch_base)
        if [ -n "$base" ]; then
          head_sha=$(git rev-parse HEAD)
          echo "Scanning ${base:0:7}..${head_sha:0:7}"
          scan_log "$base..HEAD"
        else
          echo "Scanning HEAD"
          scan_log "HEAD"
        fi
      fi
      if ! git diff --cached --quiet 2>/dev/null; then
        echo "Scanning staged changes"
        run --staged --log-level warn
      fi
    fi
    ;;
  *..*)
    require_recorded_version
    echo "Scanning $1"
    scan_log "$1"
    ;;
  *)
    fail "usage: $0 [--full | --incremental | --branch | --staged | <base>..<head>]"
    ;;
esac
