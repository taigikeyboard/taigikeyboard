#!/usr/bin/env bash
# Prepare a mobile release (iOS + Android, one version): rebuild what ships from
# this commit, tag it `mobile-<version>`, push the tag and publish the GitHub
# release with the Android APK attached.
#
# Usage: release-mobile.sh   (run by `make release-mobile`; takes no arguments)
#
# The version is whatever the tree carries — set it first with
# `make version-mobile X.Y.Z`. The release body is GitHub's generated notes;
# nobody writes notes by hand. The store What's New is one fixed sentence,
# printed at the end (docs/architecture/manual-release-notes.md). Nothing here
# touches a store: those uploads stay the maintainer's.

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
GITHUB_REPOSITORY=taigikeyboard/taigikeyboard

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

# What the last steps need, proven before the long rebuild.
[[ "$(gh api "repos/$GITHUB_REPOSITORY" --jq .permissions.push)" == true ]] ||
    fail "gh is not logged in with write access to $GITHUB_REPOSITORY"
# Not exported: only android-apk.sh gets it, not the rebuild's child processes.
read -rsp "Android APK keystore password: " keystore_password
echo
[[ -n "$keystore_password" ]] || fail "no password given"
android_apk() {
    TAIGI_APK_KEYSTORE_PASSWORD="$keystore_password" \
        bash "$REPOSITORY_DIR/tools/release/android-apk.sh" "$@"
}
android_apk check

# The one question, before anything is built, committed or pushed.
commit="$(git_repo rev-parse --short HEAD)"
count="$(git_repo rev-list --count "$previous_tag..HEAD")"
printf 'Release mobile %s from %s (%s commits since %s): rebuild, push main, tag and publish %s? [y/N] ' \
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

# A versionCode no earlier upload of this version used.
python3 "$REPOSITORY_DIR/tools/release_notes.py" set-versions --train mobile --version "$version"

# Committed before the APK is built, so the APK is the tagged commit's and a
# failed build leaves a clean tree to run again from.
git_repo add -A
git_repo commit --quiet -m "chore(release): mobile $version rebuild"
release_commit="$(git_repo rev-parse HEAD)"
apk="$(android_apk build "$version" | tail -1)"
[[ "$(git_repo rev-parse HEAD)" == "$release_commit" && -z "$(git_repo status --porcelain)" ]] ||
    fail "the checkout changed while the APK was built; nothing was pushed"

git_repo tag -a "$tag" -m "v$version"
git_repo push --quiet --atomic origin main "$tag" || {
    git_repo tag -d "$tag" > /dev/null
    fail "could not push main and $tag. If origin/main moved: git rebase origin/main, then run this again"
}

# Published releases are immutable, so the APK goes in with the release: given
# files, gh uploads them to a draft and then publishes it. The notes start is
# named because GitHub would start from the latest release, a desktop one; not
# Latest, because the website's download links point at that one.
publish=(gh release create "$tag" --repo "$GITHUB_REPOSITORY" --verify-tag --latest=false
    --title "TaigiKeyboard Mobile $version" --generate-notes --notes-start-tag "$previous_tag"
    "$apk" "$apk.sha256")
printf 'Pushed %s. Publishing its GitHub release; if this step fails, finish with:\n\n ' "$tag"
printf ' %q' "${publish[@]}"
printf '\n\n'
"${publish[@]}"

cat <<EOF

Published $tag at $(git_repo rev-parse --short HEAD) with $(basename "$apk").
Build the Play bundle and the iOS archive from this commit.
Store What's New (App Store Connect and Google Play):

  $STORE_WHATS_NEW

Copy it: printf '%s' '$STORE_WHATS_NEW' | pbcopy
EOF
