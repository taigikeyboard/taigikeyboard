# Shared VCS resolution helpers for tools/secret-scan/*.sh.
# Must stay compatible with macOS /bin/bash 3.2 (sourced under `set -uo pipefail`).

is_jj_workspace() {
  [ -d .jj ] && command -v jj >/dev/null 2>&1
}

_is_valid_git_commit() {
  local sha="$1"
  local hex_re='^[0-9a-f]{40}$'
  [[ "$sha" =~ $hex_re ]] && git cat-file -e "$sha^{commit}" 2>/dev/null
}

# Snapshot the Jujutsu working copy (@) into Git's object store and print its commit ID.
# Deliberately omits --ignore-working-copy so new/edited files in @ are exported first.
jj_snapshot_at() {
  local sha
  sha=$(jj --no-pager --color=never --quiet log -r '@' --no-graph -T 'commit_id ++ "\n"') || {
    echo "vcs-helpers: jj log -r @ failed" >&2
    return 1
  }
  if ! _is_valid_git_commit "$sha"; then
    echo "vcs-helpers: invalid jj @ commit ID: $sha" >&2
    return 1
  fi
  printf '%s\n' "$sha"
}

# Print the mutable working-copy Git commit ID (`mutable() & @`), or nothing when @ is immutable.
# Because jj's immutable set is downward-closed, @ is the sole head whenever mutable() & ::@ is non-empty.
jj_mutable_head() {
  local out
  out=$(jj --no-pager --color=never --quiet --ignore-working-copy log -r 'mutable() & @' --no-graph -T 'if(!root, commit_id ++ "\n")') || {
    echo "vcs-helpers: jj log -r mutable() & @ failed" >&2
    return 1
  }
  [ -n "$out" ] || return 0
  if ! _is_valid_git_commit "$out"; then
    echo "vcs-helpers: invalid jj commit ID for revset 'mutable() & @': $out" >&2
    return 1
  fi
  printf '%s\n' "$out"
}

# Print the boundary immutable Git commit ID(s) just below mutable() & ::@, omitting root().
# Uses parents(mutable() & ::@) ~ mutable() so immutable parents merged directly into a
# non-root mutable commit are excluded as well.
jj_mutable_bases() {
  local out line
  out=$(jj --no-pager --color=never --quiet --ignore-working-copy log -r 'heads(parents(mutable() & ::@) ~ mutable())' --no-graph -T 'if(!root, commit_id ++ "\n")') || {
    echo "vcs-helpers: jj log -r heads(parents(mutable() & ::@) ~ mutable()) failed" >&2
    return 1
  }
  [ -n "$out" ] || return 0
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    if ! _is_valid_git_commit "$line"; then
      echo "vcs-helpers: invalid jj commit ID for revset 'heads(parents(mutable() & ::@) ~ mutable())': $line" >&2
      return 1
    fi
    printf '%s\n' "$line"
  done <<<"$out"
}

# Resolve the base commit for plain-Git branch scans, or print nothing to scan from root.
# Prefers upstream/main over origin/main (for fork checkouts), then local main when HEAD
# is on another commit, then .gitleaks-scanned's watermark when an ancestor of HEAD.
resolve_git_branch_base() {
  local head_sha base_ref main_sha watermark
  head_sha=$(git rev-parse --verify --quiet HEAD 2>/dev/null) || return 0

  for base_ref in refs/remotes/upstream/main refs/remotes/origin/main; do
    if git rev-parse --verify --quiet "$base_ref" >/dev/null 2>&1; then
      git merge-base "$base_ref" "$head_sha" 2>/dev/null && return 0
    fi
  done

  if main_sha=$(git rev-parse --verify --quiet refs/heads/main 2>/dev/null) \
    && [ "$main_sha" != "$head_sha" ]; then
    git merge-base refs/heads/main "$head_sha" 2>/dev/null && return 0
  fi

  if [ -f .gitleaks-scanned ]; then
    watermark=$(sed -n 's/^commit=//p' .gitleaks-scanned)
    if [ -n "$watermark" ] \
      && git merge-base --is-ancestor "$watermark" "$head_sha" 2>/dev/null; then
      printf '%s\n' "$watermark"
      return 0
    fi
  fi

  return 0
}
