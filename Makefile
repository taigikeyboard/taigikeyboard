ENGINE := engine
DICT := dictionary

# Ensure rustup-installed cargo is on PATH. `make` runs commands in /bin/sh,
# which does not source the user's interactive shell config. Without this,
# `cargo: command not found` if zsh doesn't `source ~/.cargo/env`.
# The same shell has no mise activation, so the tools mise.toml pins go in front
# (tools/mise-path-prefix.sh; nothing when mise is not installed). Sub-makes and
# the scripts below inherit this PATH.
export PATH := $(shell sh tools/mise-path-prefix.sh)$(HOME)/.cargo/bin:$(PATH)
# make 3.81, the one macOS ships, runs a recipe line with no shell syntax itself and
# looks the command up on the PATH it started with, so `swiftformat --lint macos`
# would ignore the line above. Any SHELL other than plain /bin/sh makes every line
# go through the shell, which reads the exported PATH; this one is still sh.
SHELL := /usr/bin/env sh

# Quiet test output by default (`VERBOSE=1` restores full per-test output).
VERBOSE ?=
CARGO_TEST_FLAGS := $(if $(filter-out 0 false no,$(VERBOSE)),,-q)

# A bare `make` prints the target list; it used to run `build`, which needs macOS
# with every toolchain installed (docs/BUILDING.md).
.DEFAULT_GOAL := help

.PHONY: build protos ios-libs android-libs macos-libs ios-test test test-crate test-changed doc dict dogfood e2e help \
        fmt lint lint-ps1 lint-rust-toolchain lint-swiftui-literals lint-agent-rule-paths lint-doc-paths lint-i18n lint-ci-tool-versions hooks scan-secrets scan-secrets-full scan-private scan-branch \
        i18n i18n-test contributors \
        desktop-release desktop-patch desktop-announce release-mobile version-mobile version-desktop \
        windows-check windows-release desktop-check typing-soak typing-latency linux-check macos-rust-check web-check web-serve web-e2e \
        update-submodules

# Every generated artefact at once — platform bindings, then the iOS xcframework,
# the Android jniLibs and the macOS xcframework. Build ONLY — does NOT run tests
# (use `make test`). Refreshing all of them together is what keeps no platform
# stale behind an engine change; macOS is built here although it has its own
# release flow (USER 2026-08-15: "I think it can be merged into make build, just not released at this stage").
# macOS only, with every toolchain in docs/BUILDING.md. The steps run in this
# order, one after another (sub-makes, so `-j` cannot reorder them): the bindings
# must be regenerated before any native build compiles the protos crate.
build:
	$(MAKE) --no-print-directory protos
	$(MAKE) --no-print-directory ios-libs
	$(MAKE) --no-print-directory android-libs
	$(MAKE) --no-print-directory macos-libs
	@echo ""
	@echo "✓ build complete — Xcode: Clean Build Folder ⇧⌘K → Build"

# Regenerate the committed iOS Swift + Android Java bindings from
# engine/protos/proto/, and the macOS Swift binding from
# macos/crates/taigi-macos-ffi/proto/, then drop the protos crate's build cache
# so the next native build recompiles it. Needs protoc 36.2 and
# protoc-gen-swift; with any other protoc the engine binding step is skipped
# with a warning (gen-platform-protos.sh).
protos:
	@echo "==> Regenerating platform proto (Swift + Java)"
	bash $(ENGINE)/scripts/gen-platform-protos.sh
	@echo "==> Regenerating macOS proto (Swift)"
	bash $(ENGINE)/scripts/gen-macos-protos.sh
	@echo "==> Cleaning protos build cache"
	cd $(ENGINE) && cargo clean -p protos

# One platform's engine binary — what that platform links. Each needs only its
# own toolchain (docs/BUILDING.md § 2), so a single-platform contributor runs one.
ios-libs:
	@echo "==> Building iOS xcframework"
	cd $(ENGINE) && bash scripts/build-xcframework.sh

android-libs:
	@echo "==> Building Android jniLibs"
	cd $(ENGINE) && bash scripts/build-android-libs.sh

macos-libs:
	@echo "==> Building macOS xcframework"
	cd $(ENGINE) && bash scripts/build-macos-xcframework.sh

# Run the iOS simulator test suite through the crash-aware wrapper
# (tools/ios-test.sh): disables scheme parallelism, rejects silent test-host
# respawns in the xcresult action log, and fails on new TaigiKeyboard*.ips
# crash reports.
# Usage: make ios-test [IOS_SIMULATOR="iPhone 17"] [IOS_TEST_ARGS="-only-testing:..."]
IOS_SIMULATOR ?=
IOS_TEST_ARGS ?=
ios-test:
	$(if $(IOS_SIMULATOR),IOS_SIMULATOR="$(IOS_SIMULATOR)" )bash tools/ios-test.sh $(IOS_TEST_ARGS)

test:
	cd $(ENGINE) && cargo test $(CARGO_TEST_FLAGS) --workspace

# Per-crate scoped test: run only the crates a change touches.
# Usage: make test-crate CRATE=phonetics
test-crate:
	@if [ -z "$(CRATE)" ]; then echo "Usage: make test-crate CRATE=<name>"; exit 2; fi
	cd $(ENGINE) && cargo test $(CARGO_TEST_FLAGS) -p "$(CRATE)"

# Run only the gates this branch's changes need: tools/test_select.py maps every
# path changed since BASE (default: merge-base with jj trunk(), upstream/main, or
# origin/main; plus uncommitted and untracked files) to its platform commands. PLATFORM=engine,macos narrows it;
# `python3 tools/test_select.py` without --run prints the selection.
# Usage: make test-changed [BASE=origin/main] [PLATFORM=engine,macos]
test-changed:
	$(if $(filter-out 0 false no,$(VERBOSE)),VERBOSE=1 )python3 tools/test_select.py --run $(if $(BASE),--base $(BASE)) $(if $(PLATFORM),--platform $(PLATFORM)) $(if $(filter-out 0 false no,$(VERBOSE)),--verbose)

# Generate rustdoc HTML for the workspace and open in browser. Excludes
# android-jni because it shares `[lib] name = "rust_taigi"` with swift-ffi
# and rustdoc cannot emit two crates to the same target/doc/<name>/ path.
# To inspect android-jni instead, run:
#   cd engine && cargo doc --no-deps -p android-jni --document-private-items --open
doc:
	cd $(ENGINE) && cargo doc --no-deps --workspace --document-private-items --exclude android-jni --open

# Full dictionary regeneration: per-source pipeline (run.sh) then aggregate
# merge + bin + fst + audit + deploy to assets/dictionaries/, which every platform
# packages (build.sh).
# The submodule check is here as well as in dictionary/common/taigi_bridge.py
# because they answer different questions. This one fails in milliseconds before
# a ~10-minute run starts, for the one entry point people actually type; the
# Python one is the correctness boundary that also covers the tests and direct
# `python3 -m pipeline.run` invocations.
dict:
	@test -f taigi-converter/src/converter.js || { \
	  echo "make dict: taigi-converter submodule is not checked out."; \
	  echo "  git submodule update --init --recursive   (or: make update-submodules)"; \
	  exit 1; }
	bash $(DICT)/run.sh
	bash $(DICT)/build.sh

# Generate i18n native resources + Kotlin accessors from i18n/*.json (mirror of `make dict`:
# committed output, not a per-compile step). Re-run after editing any i18n/*.json source. (in-app
# i18n/content/*.json is a separate nested schema the platforms decode directly — NOT emitted here;
# the glob is non-recursive, so the content/ subfolder is skipped.)
# POJ is hand-authored alongside tailo (the `poj` value in each key); no derive step.
i18n:
	python3 tools/i18n/generate.py

# Unit tests under tools/i18n: codegen core (validation, escaping, scope filter, GeneratedMap,
# format/plural) and the translation-suggestion apply script.
# Pure-Python, no Android/iOS toolchain needed — runs the same logic the platform builds compile against.
i18n-test:
	python3 -m unittest discover -s tools/i18n -p 'test_*.py'

# Mobile Contributors page: GitHub contributors (bots excluded) + avatars into iOS + Android.
# Needs an authenticated `gh`; rerun when someone new contributes.
contributors:
	python3 tools/contributors.py

# Generate continuous-input dogfood test table (TL/POJ/TPS + 漢字) from the
# built dictionary.csv. Random each run; prints to stdout for manual on-device
# testing. Requires `make dict` to have produced dictionary/output/dictionary.csv.
dogfood:
	python3 $(DICT)/tools/gen_dogfood.py

# End-to-end run (docs/architecture/e2e-testing-roadmap.md): drive PLATFORM's
# test-mode build through every e2e/scenarios/*.json, then analyze. Report:
# $(E2E_RUN)/report.md; exit 1 on a failed scenario or a bug / perf finding.
# E2E_ONLY=<scenario-id> runs one scenario.
# `:=` inside ifndef: the timestamp is taken once, so the driver and the
# analyzer see the same directory.
ifndef E2E_RUN
E2E_RUN := $(CURDIR)/e2e/runs/$(shell date +%Y%m%d-%H%M%S)
endif
e2e:
	@test -n "$(PLATFORM)" && test -x e2e/drivers/$(PLATFORM)/run.sh \
	  || { echo "usage: make e2e PLATFORM=<platform with e2e/drivers/<platform>/run.sh>" >&2; exit 1; }
	e2e/drivers/$(PLATFORM)/run.sh "$(E2E_RUN)" $(E2E_ONLY)
	python3 e2e/analyzer/analyze.py --run "$(E2E_RUN)"

# Host-side gate for the Windows input method (no Windows machine needed):
# i18n check + native tests for the pure crates + clippy against the
# x86_64-pc-windows-gnu target (full crate graph via mingw-w64) + cargo check
# against x86_64-pc-windows-msvc for the C-free crates. Compilation proof only;
# behaviour is the dogfood run-book's (docs/architecture/windows-roadmap.md W13).
windows-check:
	$(MAKE) -C windows check

# The desktop-shared crates (`desktop/`: the pure Rust every desktop
# link): native tests + clippy + fmt + i18n check, any host.
desktop-check:
	$(MAKE) -C desktop check

# Stateful, multi-persona desktop typing soak over `taigi-desktop-core::session`,
# shipped dictionaries, and SQLite user-data stores.
# Usage: make typing-soak [SECS=1800] [SEED=0x...] [OUT_DIR=...]
typing-soak:
	$(if $(SECS),TAIGI_SOAK_SECS=$(SECS) )$(if $(SEED),TAIGI_SOAK_SEED=$(SEED) )$(if $(OUT_DIR),TAIGI_SOAK_OUT_DIR=$(abspath $(OUT_DIR)) )cargo test --release --manifest-path desktop/Cargo.toml -p taigi-desktop-soak --test typing_soak typing_soak_run -- --ignored --nocapture

# Typing latency of this tree against the fixed budget per key.
# Usage: make typing-latency [PLATFORM=desktop|ios|android|web|macos-ui|web-ui] [ROUNDS=10]
# macos-ui links the archive `make macos-libs` built.
typing-latency:
	python3 tools/typing_latency.py$(if $(PLATFORM), --platform $(PLATFORM))$(if $(ROUNDS), --rounds $(ROUNDS))

# The macOS Cargo workspace (`macos/`: the `taigi-macos-ffi` archive the app
# links): native tests + clippy + fmt, any host. Here, not in macos/Makefile,
# which never builds Rust. The Swift suite is `make -C macos test`, after
# `make build` rebuilt the archive. Plain fmt, never `--all`: `--all` also
# checks path dependencies, i.e. the engine crates.
macos-rust-check:
	cargo test $(CARGO_TEST_FLAGS) --manifest-path macos/Cargo.toml --workspace --locked
	cargo clippy --manifest-path macos/Cargo.toml --workspace --all-targets --locked -- -D warnings
	cargo fmt --check --manifest-path macos/Cargo.toml

# The Linux input method's host gate (docs/architecture/linux-roadmap.md L12):
# native tests + clippy for `linux/` (zbus + GTK build on macOS), a cross
# build of the engine for x86_64- and aarch64-unknown-linux-gnu via cargo-zigbuild, fmt,
# i18n check. Compilation proof only; behaviour is the dogfood run-book's.
linux-check:
	$(MAKE) -C linux check

# The web version's gate: the wasm build, a Node smoke test over the real
# dictionaries, clippy, tsc (typecheck), biome, fmt. Any host; tools from `mise install`.
web-check:
	$(MAKE) -C web check

# The page on http://127.0.0.1:8000, built from source.
web-serve:
	$(MAKE) -C web serve

# Playwright in Chromium, Firefox and WebKit over the real engine and dictionaries.
web-e2e:
	$(MAKE) -C web e2e

# Stage every desktop platform on this version's draft release: the package
# here; the Windows installer, the Linux packages and the two Chrome Web Store zips
# (ChromeOS, browser extension) on GitHub-hosted runners (tools/release/stage-desktop.sh). The builds cannot share a machine, so
# this drives the others rather than pretending they are one build. All or
# none: a draft holding installers from two commits is not something a tag
# can describe (a patch is a smaller release, not a half: desktop-patch).
# The monthly train (desktop-train.yml) stages full releases, started from Discord; this is
# a manual re-stage. Nothing it does reaches a user — publishing the draft does,
# and that publish announces the release itself.
desktop-release:
	bash tools/release/stage-desktop.sh

# A patch release of ONE platform (PLATFORM=macos|windows|linux|chromeos|extension): its own
# version, holding only that platform's installers; announcing it leaves the
# other platforms on the version they have (docs/architecture/desktop-release.md).
desktop-patch:
	@test -n "$(PLATFORM)" || { echo "usage: make desktop-patch PLATFORM=macos|windows|linux|chromeos|extension" >&2; exit 2; }
	bash tools/release/stage-desktop.sh $(PLATFORM)

# Announce a desktop release a person has already published: prove each
# installer downloads anonymously, mirror it to dl.taigikeyboard.tw, point the
# website at the mirror, wait for the live appcasts; print what the workflow's
# cask bump and Chrome Web Store submit take next, and the #announcements text
# (not posted). Needs `aws` and the R2_*
# credentials (docs/architecture/desktop-release.md). Publishing the release runs this automatically
# (`.github/workflows/desktop-announce.yml`); this target is the same script by
# hand, for a re-run after a failed job or an expired token.
desktop-announce:
	bash tools/release/announce-release.sh $(RELEASE_FLAGS)

# Cut a Windows release — on a Windows machine, from Git Bash: release
# builds, signing, the Inno Setup installer, and staging it on the same draft
# desktop release the macOS package goes on (windows/scripts/release-app.sh;
# procedure and one-time setup in docs/architecture/windows-release.md). It
# announces nothing — `make desktop-announce` does, after a
# person has tested and published. Releases are built and signed in CI; this is
# the by-hand path, and needs WINDOWS_SIGNING_THUMBPRINT.
windows-release:
	bash windows/scripts/release-app.sh --force --publish $(RELEASE_FLAGS)

# Set a release train's marketing version. Two trains, two numbers: mobile
# (iOS + Android share one) and desktop (macOS + Windows + Linux share one),
# moving independently:
#
#   make version-mobile 3.6.7
#   make version-desktop 2026.12.0   (CalVer YYYY.M.P)
#
# Policy and semantics: docs/architecture/manual-release-notes.md § Set the version.
# The iOS `.pbxproj` is maintainer-owned (agents never edit it — AGENTS.md Core Principle 1); this target is the
# maintainer running that edit.
#
# The version is a bare word, which make reads as a second goal — so it gets a
# do-nothing rule, declared only while one version target is among the goals. A
# mistyped target on any other command line still fails the way it should. One
# train per invocation: both targets on one line would read the same bare word.
VERSION_TARGETS := version-mobile version-desktop
VERSION_ARGS := $(filter-out $(VERSION_TARGETS),$(MAKECMDGOALS))
ifneq ($(filter $(VERSION_TARGETS),$(MAKECMDGOALS)),)
ifneq ($(words $(filter $(VERSION_TARGETS),$(MAKECMDGOALS))),1)
$(error one release train per invocation: make version-mobile X.Y.Z  or  make version-desktop YYYY.M.P)
endif
ifneq ($(VERSION_ARGS),)
$(eval $(VERSION_ARGS):;@:)
endif
endif

version-mobile version-desktop:
	@version="$(firstword $(VERSION_ARGS) $(VERSION))"; \
	if [ -z "$$version" ]; then echo "Usage: make version-mobile <MAJOR.MINOR.PATCH> | make version-desktop <YYYY.M.P>"; exit 2; fi; \
	python3 tools/release_notes.py set-versions --train "$(patsubst version-%,%,$@)" --version "$$version"

# Release the mobile version the tree carries: rebuild, tag `mobile-<version>`,
# and publish the GitHub release with generated notes and the signed Android APK
# (asks for the APK key's password and one y/N first); store uploads stay manual.
release-mobile:
	bash tools/release/release-mobile.sh

# ---------------------------------------------------------------------------
# Formatting & lint — apply across all stacks (`fmt`) or check (`lint`).
# ---------------------------------------------------------------------------
#   Rust    rustfmt over all six workspaces (fmt); clippy -D warnings over the
#           engine, desktop-shared, macOS and web crates (lint); rustdoc -D
#           warnings over the engine workspace (lint). The Windows and
#           Linux workspaces are linted by `make windows-check` /
#           `make linux-check`, which need their cross targets.
#   Swift   SwiftFormat (Nick Lockwood) — config: .swiftformat (version: mise.toml).
#           No SwiftUI call takes a string literal as its text
#           (lint-swiftui-literals; tools/swiftui_literals.py says why).
#   Kotlin  Spotless Gradle plugin — wired in android/app/build.gradle.kts
#           (spotlessCheck doubles as ktlint).
#   JS      Biome — config: web/biome.json (version: mise.toml); TypeScript
#           (`tsc --noEmit` checkJs) — configs: web/tsconfig.*.json (`web/types/`).
#   PS      every tracked .ps1 is ASCII (lint-ps1; its message says why).
#   Agents  `.claude/rules/` names the same paths as docs/contributing/README.md
#           (lint-agent-rule-paths; tools/agent_rule_paths.py says why).
#   Docs    every repo path a living doc names exists
#           (lint-doc-paths; tools/doc_paths.py says why).
#   i18n    generated artifacts match i18n/*.json and validation passes
#           (lint-i18n; tools/i18n/check.py).
#   CI      workflow/action tool pins and .gitleaks-scanned match mise.toml
#           (lint-ci-tool-versions; tools/ci_tool_versions.py says why).
# CI runs the same checks (.github/workflows/).
RUST_WORKSPACES := engine desktop windows linux macos

fmt:
	for ws in $(RUST_WORKSPACES); do cargo fmt --all --manifest-path $$ws/Cargo.toml || exit 1; done
	$(MAKE) -C web fmt
	swiftformat ios macos
	cd android && ./gradlew spotlessApply

lint: lint-ps1 lint-rust-toolchain lint-swiftui-literals lint-agent-rule-paths lint-doc-paths lint-i18n lint-ci-tool-versions
	for ws in $(RUST_WORKSPACES); do cargo fmt --all --check --manifest-path $$ws/Cargo.toml || exit 1; done
	cargo clippy --manifest-path $(ENGINE)/Cargo.toml --workspace --all-targets --locked -- -D warnings
	cargo clippy --manifest-path $(ENGINE)/Cargo.toml -p dispatch --features e2e-trace --lib --test e2e_trace --locked -- -D warnings
	RUSTDOCFLAGS="-D warnings" cargo doc --manifest-path $(ENGINE)/Cargo.toml --no-deps --workspace --exclude android-jni --locked
	RUSTDOCFLAGS="-D warnings" cargo doc --manifest-path $(ENGINE)/Cargo.toml --no-deps -p android-jni --locked
	RUSTDOCFLAGS="-D warnings" cargo doc --manifest-path $(ENGINE)/Cargo.toml --no-deps -p dispatch --features e2e-trace --locked
	cargo clippy --manifest-path desktop/Cargo.toml --workspace --exclude taigi-desktop-soak --all-targets --locked -- -D warnings
	cargo clippy --manifest-path desktop/Cargo.toml -p taigi-desktop-soak --all-targets --locked -- -D warnings
	cargo clippy --manifest-path macos/Cargo.toml --workspace --all-targets --locked -- -D warnings
	$(MAKE) -C web lint
	swiftformat --lint ios   # one directory per call: `--lint ios macos` reads macos as --lint's value
	swiftformat --lint macos
	cd android && ./gradlew spotlessCheck

# Every rust-toolchain.toml names the root's version, and this shell resolves it,
# so local clippy / rustfmt are CI's (tools/rust-toolchain.sh).
lint-rust-toolchain:
	bash tools/rust-toolchain.sh check

lint-swiftui-literals:
	python3 tools/swiftui_literals.py

lint-agent-rule-paths:
	python3 tools/agent_rule_paths.py

lint-doc-paths:
	python3 tools/doc_paths.py

lint-i18n:
	python3 tools/i18n/check.py

lint-ci-tool-versions:
	python3 tools/ci_tool_versions.py

lint-ps1:
	@perl -e 'my @cmd = (-d ".jj" && system("command -v jj >/dev/null 2>&1") == 0) ? ("jj", "--no-pager", "--color=never", "--quiet", "file", "list", "-T", q{path ++ "\0"}, "--", "root-glob:**/*.ps1") : qw(git ls-files -z -- *.ps1); open my $$ls, "-|", @cmd or die $$!; my @files = do { local $$/ = "\0"; map { chomp; $$_ } <$$ls> }; close $$ls or die "@cmd failed\n"; my (%seen, $$bad); for my $$f (@files) { next unless length($$f) && !$$seen{$$f}++ && -f $$f; open my $$fh, "<:raw", $$f or die "$$f: $$!\n"; my $$n = 0; while (<$$fh>) { $$n++; if (/[^\t\r\n\x20-\x7e]/) { print "$$f:$$n: non-ASCII byte (Windows PowerShell 5.1 reads BOM-less scripts as ANSI)\n"; $$bad = 1 } } } exit($$bad ? 1 : 0)'

# Point git at the repo's tracked hooks. Per clone, not per checkout — core.hooksPath
# lives in .git/config, so a fresh clone has no gate until this runs. That is why the
# same scan also runs in CI, which no clone can skip.
hooks:
	git config core.hooksPath .githooks
	@echo "✓ core.hooksPath = .githooks — staged changes and the commit message are now scanned at every commit"
	@command -v gitleaks >/dev/null 2>&1 || echo "⚠ gitleaks not installed; the hook will pass through until you run: mise install (or: brew install gitleaks)"

# Scan for credentials. Both targets are tools/secret-scan/gitleaks-scan.sh, which is also
# what CI runs — the coverage rules, the baseline checks and the exit-code
# handling live there so the local gate and the CI gate cannot drift apart.
#
# Routine local pre-PR and branch checks should use `make scan-branch` below, not
# `make scan-secrets`. scan-secrets is the repo-wide watermark audit (and CI's
# weekly/fallback sweep) covering every non-snapshot ref that .gitleaks-scanned's
# watermark does not already vouch for (including the snapshotted jj `@` working
# copy when `.jj/` exists, while keeping abandoned `refs/jj/*` snapshot refs
# excluded). scan-secrets-full rescans everything and prints the new baseline to
# write into .gitleaks-scanned — needed after a gitleaks upgrade, a
# .gitleaks.toml or .gitleaksignore change, or a history rewrite.
scan-secrets:
	./tools/secret-scan/gitleaks-scan.sh

scan-secrets-full:
	./tools/secret-scan/gitleaks-scan.sh --full

# Scan every tracked text file for the personal identifiers in the maintainer's
# private denylist (see tools/secret-scan/private-denylist-scan.sh; in colocated
# jj workspaces this reads working-copy `@` files via `jj file list`; in plain
# Git, staged additions are also checked by the pre-commit hook). Binaries and
# untracked/ignored files outside `@` are not read. Without the list it passes.
scan-private:
	./tools/secret-scan/private-denylist-scan.sh --tree

# Default local pre-PR and branch gate: gitleaks over the live branch
# (`jj mutable() & ::@` or plain-Git `base..HEAD` + staged), tree denylist scan,
# and commit descriptions against the private denylist. Run before opening a PR
# (also invoked automatically by .claude/hooks/lint-before-pr.sh).
scan-branch:
	./tools/secret-scan/scan-branch.sh

# Pull the latest remote-default-branch commit for the taigi-converter submodule
# into the working tree. Submodules always record a pinned SHA, so review + commit
# the gitlink bump afterwards.
update-submodules:
	git submodule update --init --remote --recursive
	@echo ""
	@echo "✓ submodule pulled to latest. Gitlink bump to review + commit:"
	@git submodule status

help:
	@echo "Build and test (commands per platform: docs/BUILDING.md; VERBOSE=1 restores full per-test output)"
	@echo "  make test               cargo test --workspace (engine, includes doctests)"
	@echo "  make test-crate CRATE=<name>  cargo test for one engine crate"
	@echo "  make test-changed [BASE=<ref>] [PLATFORM=engine,macos]  Only the gates the branch's changes need"
	@echo "  make doc                Build rustdoc HTML for the engine workspace and open it"
	@echo "  make protos             Regenerate the committed Swift + Java protobuf bindings (protoc 36.2)"
	@echo "  make ios-libs           Engine xcframework for iOS (macOS host)"
	@echo "  make android-libs       Engine jniLibs for Android (cargo-ndk + NDK)"
	@echo "  make macos-libs         Engine xcframework for the macOS input method (macOS host)"
	@echo "  make build              All four above, in order (macOS host, every toolchain; no tests)"
	@echo "  make ios-test           Run iOS simulator tests via tools/ios-test.sh (IOS_SIMULATOR, IOS_TEST_ARGS)"
	@echo "  make desktop-check      Native gate for the desktop-shared crates (desktop/)"
	@echo "  make typing-soak        Stateful desktop typing soak (SECS=1800 default; e.g. SECS=600)"
	@echo "  make typing-latency     Typing latency against the fixed budget per key (PLATFORM=desktop|ios|android|web|macos-ui|web-ui, ROUNDS=10)"
	@echo "  make macos-rust-check   Native gate for the macOS Cargo workspace (macos/)"
	@echo "  make linux-check        Host-side compile + test gate for the Linux input method"
	@echo "  make windows-check      Host-side compile + test gate for the Windows input method"
	@echo "  make web-check          Wasm build + Node smoke test + typecheck + lint for the web version"
	@echo ""
	@echo "Data and content"
	@echo "  make dict               Full dictionary regeneration into assets/dictionaries/ (needs taigi-converter)"
	@echo "  make i18n               Regenerate app-UI i18n native resources from i18n/*.json"
	@echo "  make i18n-test          Run the i18n codegen + production-content unit tests"
	@echo "  make contributors       Refresh the mobile Contributors page avatars from GitHub (needs gh auth)"
	@echo "  make dogfood            Print continuous-input dogfood test table (TL/POJ/TPS + 漢字)"
	@echo "  make e2e PLATFORM=linux End-to-end run on the Linux VM (test-mode build) + analyzer report"
	@echo "  make e2e PLATFORM=linux-desktop  Same, inside both Linux VMs' real desktop sessions (GNOME+IBus, KDE+Fcitx5)"
	@echo "  make update-submodules  Pull latest for all submodules (review + commit gitlink bumps)"
	@echo ""
	@echo "Quality and hooks"
	@echo "  make fmt                Apply formatting: rustfmt (5 workspaces) + SwiftFormat + Spotless"
	@echo "  make lint               Check it: rustfmt + clippy (engine, desktop, macos, web) + cargo doc (engine) + web typecheck/biome + SwiftFormat + SwiftUI literals + Spotless + i18n"
	@echo "  make hooks              Activate the repo's git hooks in this clone (secret scan on commit)"
	@echo "  make scan-branch        Default local pre-PR gate (live branch credentials, tree denylist, commit descriptions)"
	@echo "  make scan-secrets       Repo-wide credential audit since .gitleaks-scanned"
	@echo "  make scan-secrets-full  Rescan the whole history and re-baseline .gitleaks-scanned"
	@echo "  make scan-private       Scan tracked files against the maintainer's private denylist"
	@echo ""
	@echo "Maintainer releases"
	@echo "  make version-mobile 3.6.7   Set the mobile train's version (iOS + Android)"
	@echo "  make release-mobile     Rebuild, tag mobile-<version>, publish its GitHub release with the Android APK"
	@echo "  make version-desktop 2026.12.0  Set the desktop train's CalVer version (macOS + Windows + Linux + ChromeOS + browser extension)"
	@echo "  make windows-release    Build + package + stage the installer on the draft (on Windows)"
	@echo "  make desktop-release    Stage every desktop platform on the draft (hosted runners)"
	@echo "  make desktop-patch PLATFORM=linux  Stage ONE platform's patch release on its own draft"
	@echo "  make desktop-announce   Announce a published desktop release (website + appcasts)"
