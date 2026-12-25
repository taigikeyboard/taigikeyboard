#!/usr/bin/env bash
# Rebuild and push a dictionary source refresh, for kautian-watch.yml and
# taigitv-watch.yml. CI only: `push` commits to the checkout it runs in.
#
#   dictionary_refresh.sh pending <source>
#       Is an automation/<source>-* branch still waiting for the maintainer?
#       Writes pending=true|false and retry=<branches without a PR>.
#   dictionary_refresh.sh push <source> <commit message> <source path>...
#       Runs `make dict` on the updated source, commits it with the rebuilt
#       artifacts and pushes a new branch. Writes branch=<name> and head=<commit>.
#
# Outputs go to $GITHUB_OUTPUT.
set -euo pipefail

command="$1" source_name="$2"
shift 2

pending() {
  # A refresh branch without a closed PR still awaits the maintainer.
  # Merged branches are deleted on merge; one closed unmerged lingers.
  # Assigned first: a failing command substitution in a `for` list would
  # not stop the script under `set -e`.
  local branches existing closed open pending="" retry=""
  branches=$(git ls-remote --heads origin "refs/heads/automation/$source_name-*" | sed 's#.*refs/heads/##')
  for existing in $branches; do
    closed=$(gh api "repos/$GITHUB_REPOSITORY/pulls?state=closed&head=$GITHUB_REPOSITORY_OWNER:$existing" --jq length)
    if [ "$closed" = 0 ]; then pending="$pending $existing"; fi
  done
  if [ -z "$pending" ]; then
    echo "pending=false" >> "$GITHUB_OUTPUT"
    return
  fi
  echo "::notice::Dictionary refresh branch awaiting maintainer:$pending"
  # A branch whose PR creation failed gets its PR on a later run.
  for existing in $pending; do
    open=$(gh api "repos/$GITHUB_REPOSITORY/pulls?state=open&head=$GITHUB_REPOSITORY_OWNER:$existing" --jq length)
    if [ "$open" = 0 ]; then retry="$retry $existing"; fi
  done
  {
    echo "pending=true"
    echo "retry=${retry# }"
  } >> "$GITHUB_OUTPUT"
}

push() {
  local message="$1" changed unexpected branch
  shift
  local allowed=(
    "$@"
    dictionary/docs/SOURCES.md
    dictionary/output/alignment_report.txt
    dictionary/output/dictionary.csv
    dictionary/output/walker_lm_stats.txt
    dictionary/word-keys.tsv
    assets/dictionaries/association.bin
    assets/dictionaries/dictionary.bin
    assets/dictionaries/dictionary.fst
    assets/dictionaries/syllables.fst
  )
  git submodule update --init taigi-converter
  python -m pip install -r dictionary/requirements.txt
  # The pinned version, host target only (.github/actions/setup-rust's reason).
  RUSTUP_TOOLCHAIN="$(bash tools/rust-toolchain.sh)"
  export RUSTUP_TOOLCHAIN
  rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal --no-self-update
  # Includes binary round trips, POJ integrity and known FST key gates.
  # Corpus membership errors remain fatal; never discard existing counts.
  make dict
  changed=$(git diff --name-only)
  unexpected=$(grep -vxF -f <(printf '%s\n' "${allowed[@]}") <<< "$changed" || true)
  if [ -n "$unexpected" ]; then
    echo "::error::Unexpected generated changes: ${unexpected//$'\n'/ }"
    exit 1
  fi
  git add -- "${allowed[@]}"
  branch="automation/$source_name-$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"
  git switch -c "$branch"
  git -c user.name='github-actions[bot]' \
    -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
    commit -m "$message"
  git push origin "HEAD:refs/heads/$branch"
  {
    echo "head=$(git rev-parse HEAD)"
    echo "branch=$branch"
  } >> "$GITHUB_OUTPUT"
}

case "$command" in
  pending | push) "$command" "$@" ;;
  *)
    echo "unknown command: $command" >&2
    exit 2
    ;;
esac
