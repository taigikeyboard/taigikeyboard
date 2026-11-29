#!/usr/bin/env bash
# Prepare a mobile release (iOS + Android, one version): rebuild what ships from
# this commit, then tag it `mobile-<version>` and push the tag.
#
# Usage: release-mobile.sh   (run by `make release-mobile`; takes no arguments)
#
# The version is whatever the tree carries — set it first with
# `make version-mobile X.Y.Z`. The pushed tag fires mobile-release.yml, which
# publishes the GitHub release with GitHub's generated notes; nobody writes
# notes by hand. The store What's New is one fixed sentence, printed at the end
# (docs/architecture/manual-release-notes.md). Nothing here uploads a build or
# touches a store: those steps stay the maintainer's.

set -euo pipefail

# The store What's New for every mobile release (USER 2026-11-29: release notes
# are a formality few users read).
STORE_WHATS_NEW="Bug fixes and improvements."

fail() {
    echo "error: $*" >&2
    exit 1
}

REPOSITORY_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
git_repo() { git -C "$REPOSITORY_DIR" "$@"; }

[[ "$(git_repo branch --show-current)" == main ]] || fail "run from main"
[[ -z "$(git_repo status --porcelain --ignore-submodules=none)" ]] || fail "the worktree has uncommitted changes"
git_repo fetch --prune --tags --force --quiet origin
git_repo merge --ff-only --quiet origin/main

# The same parser check-versions uses (one versionName, or an error).
version="$(python3 -c 'import sys; sys.path.insert(0, sys.argv[1]); import release_notes as r
print(r.parse_android_version_name(r.read_text_file(r.Path(sys.argv[2]), r.ANDROID_GRADLE_FILE)))' \
    "$REPOSITORY_DIR/tools" "$REPOSITORY_DIR")"
# Proves iOS carries the same number; a half-applied bump stops here with
# check-versions' own message (fix: make version-mobile <version>).
python3 "$REPOSITORY_DIR/tools/release_notes.py" check-versions --train mobile --version "$version"

tag="mobile-$version"
git_repo rev-parse --verify --quiet "refs/tags/$tag" > /dev/null &&
    fail "$tag already exists — set the next version with make version-mobile X.Y.Z"
previous_tag="$(git_repo describe --tags --abbrev=0 --match 'mobile-*' HEAD)" ||
    fail "no earlier mobile-* tag on main's history"

# The one question, before anything is built, committed or pushed.
commit="$(git_repo rev-parse --short HEAD)"
count="$(git_repo rev-list --count "$previous_tag..HEAD")"
printf 'Release mobile %s from %s (%s commits since %s): rebuild, push main, tag and push %s? [y/N] ' \
    "$version" "$commit" "$count" "$previous_tag" "$tag"
read -r answer || answer=""
[[ "$answer" == y || "$answer" == Y ]] || fail "nothing done"

make -C "$REPOSITORY_DIR" i18n
# Only when a dictionary input moved — the pipeline code and data, or the
# converter it calls: the committed outputs rebuild byte-differently every run,
# so an unconditional pass commits noise.
if ! git_repo diff --quiet "$previous_tag" HEAD -- taigi-converter \
    dictionary/sources dictionary/supplementary dictionary/build dictionary/common \
    dictionary/pipeline dictionary/shared dictionary/run.sh dictionary/build.sh \
    dictionary/requirements.txt; then
    RELEASE_VERSION="v$version" make -C "$REPOSITORY_DIR" dict
fi
# Always: a clean tree proves nothing about the gitignored engine binaries
# (docs/architecture/build-artifacts.md § A release rebuilds first).
make -C "$REPOSITORY_DIR" build

if [[ -n "$(git_repo status --porcelain)" ]]; then
    git_repo add -A
    git_repo commit --quiet -m "chore(release): mobile $version rebuild"
    git_repo push --quiet origin main
fi

commit="$(git_repo rev-parse --short HEAD)"
git_repo tag -a "$tag" -m "v$version"
git_repo push --quiet origin "$tag"

cat <<EOF

Tagged $tag at $commit. mobile-release.yml now publishes its GitHub release.
Store What's New (App Store Connect and Google Play):

  $STORE_WHATS_NEW

Copy it: printf '%s' '$STORE_WHATS_NEW' | pbcopy
EOF
