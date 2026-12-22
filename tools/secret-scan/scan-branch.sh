#!/usr/bin/env bash
# Unified local branch secret and personal-identifier scan (`make scan-branch`,
# also invoked before `gh pr create` by .claude/hooks/lint-before-pr.sh).
#
# Runs all checks in one pass so every finding is reported together:
#   1. gitleaks-scan.sh --branch (jj mutable() & ::@ after snapshotting @, or Git base..HEAD + staged)
#   2. private-denylist-scan.sh --tree (jj working copy @ files, or Git tracked files)
#   3. private-denylist-scan.sh --staged (plain Git with staged changes only)
#   4. private-denylist-scan.sh --stdin over branch commit descriptions
#
# Exit 0 clean, 1 on findings or tool failure, 2 on invalid arguments.
set -uo pipefail

if [ "$#" -gt 0 ]; then
  echo "usage: $0" >&2
  exit 2
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$(git rev-parse --show-toplevel)" || exit 1
source "$SCRIPT_DIR/vcs-helpers.sh"

MSGS_FILE=$(mktemp)
trap 'rm -f "$MSGS_FILE"' EXIT

status=0

"$SCRIPT_DIR/gitleaks-scan.sh" --branch || status=1
"$SCRIPT_DIR/private-denylist-scan.sh" --tree || status=1

if ! is_jj_workspace && ! git diff --cached --quiet 2>/dev/null; then
  "$SCRIPT_DIR/private-denylist-scan.sh" --staged || status=1
fi

if is_jj_workspace; then
  if ! jj --no-pager --color=never --quiet log -r 'mutable() & ::@' --no-graph -T 'description ++ "\n"' >"$MSGS_FILE"; then
    echo "scan-branch: failed to read jj commit descriptions" >&2
    status=1
  elif [ -s "$MSGS_FILE" ]; then
    "$SCRIPT_DIR/private-denylist-scan.sh" --stdin 'branch commit descriptions (mutable() & ::@)' <"$MSGS_FILE" || status=1
  fi
else
  if git rev-parse --verify --quiet HEAD >/dev/null 2>&1; then
    base=$(resolve_git_branch_base)
    if [ -n "$base" ]; then
      msg_range="$base..HEAD"
      msg_label="branch commit descriptions (${base:0:7}..HEAD)"
    else
      msg_range="HEAD"
      msg_label="branch commit descriptions (HEAD)"
    fi
    if ! git log --format=%B "$msg_range" >"$MSGS_FILE"; then
      echo "scan-branch: failed to read git commit descriptions" >&2
      status=1
    elif [ -s "$MSGS_FILE" ]; then
      "$SCRIPT_DIR/private-denylist-scan.sh" --stdin "$msg_label" <"$MSGS_FILE" || status=1
    fi
  fi
fi

exit "$status"
