# Dev loop for the Windows input method. Two audiences:
#
#   * on the macOS host: `make check` is the whole gate — native tests for the
#     host-testable crates + cross-target checks for every crate the workspace
#     holds (docs/architecture/windows-roadmap.md W13), plus `check-box`: the
#     settings, platform and update crates' clippy + tests on the Windows box over ssh (W17 — its
#     WinUI dependency has no host build). Compilation proof only, never
#     behaviour;
#   * on a Windows machine: `make build` produces the release DLL + exe;
#     `make install` registers the DLL (elevated prompt) — see README.md.
#
# The repo-root `make windows-check` / `make windows-release` forward here.

export PATH := $(HOME)/.cargo/bin:$(PATH)

# Quiet test output by default (`VERBOSE=1` restores full per-test output).
VERBOSE ?=
CARGO_TEST_FLAGS := $(if $(filter-out 0 false no,$(VERBOSE)),,-q)

.PHONY: help i18n-check test check-gnu check-msvc check-dll check-box check fmt lint build install uninstall reload release clean

# Crates with no C dependency: these are the ones the MSVC target can be
# checked for from macOS. A crate that pulls in C (the engine's bundled
# rusqlite behind `dispatch/user-data`, and so the settings exe) is gnu-only here — see
# rust-toolchain.toml. The TSF crate links the
# `windows` bindings, which do not build for a macOS host at all: its unit
# tests are type-checked by `check-gnu` (`--all-targets`) and RUN only on a
# Windows machine (`cargo test -p taigi-windows-tsf`). Both rosters grow with
# the workspace; they name what exists today. The shared `taigi-desktop-core`
# / `-storage` crates are tested in their own workspace (`make -C desktop
# test`); `check-gnu` still compiles them for the Windows target through the
# graph.
MSVC_CHECKABLE := -p taigi-windows-platform -p taigi-windows-update
HOST_TESTABLE  := -p taigi-windows-platform -p taigi-windows-update -p taigi-windows-settings

help:
	@echo "Windows input method — dev loop"
	@echo ""
	@echo "  make check       - The gate: i18n check + native tests + gnu clippy + msvc check + check-box"
	@echo "  make test        - Native tests for the host-testable crates (VERBOSE=1 for full per-test output)"
	@echo "  make check-gnu   - clippy -D warnings, full graph, target x86_64-pc-windows-gnu"
	@echo "  make check-msvc  - cargo check for the C-free crates, targets x86_64 + aarch64-pc-windows-msvc"
	@echo "  make check-dll   - GNU release link of TaigiKeyboard.dll + export-table check (W13)"
	@echo "  make check-box   - Settings + platform + update crates: clippy, tests and the release link on the Windows box, pushed HEAD (W17)"
	@echo "  make i18n-check  - Fail if the generated i18n Rust is stale"
	@echo "  make fmt         - cargo fmt"
	@echo "  make build       - (Windows) cargo build --release for the shipping target"
	@echo "  make install     - (Windows, elevated) build and register the text service from this checkout"
	@echo "  make uninstall   - (Windows, elevated) unregister it"
	@echo "  make reload      - (Windows, elevated) re-register without rebuilding"
	@echo "  make release     - (Windows) build, package with Inno Setup and publish (scripts/release-app.sh);"
	@echo "                     pass RELEASE_FLAGS=--skip-sign — no certificate, unsigned is the channel"

# The generated strings (`desktop/crates/taigi-desktop-core/src/strings/
# generated.rs`) and this workspace's `installer/Messages.iss` are written by
# the repo-root `make i18n`; a stale copy would compile strings that no longer
# match their source. Same gate the macOS and desktop Makefiles run.
i18n-check:
	python3 ../tools/i18n/check.py

test: i18n-check
	cargo test $(CARGO_TEST_FLAGS) $(HOST_TESTABLE)

check-gnu:
	cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings

# Both 64-bit MSVC targets that ship (x64; Arm64, docs/architecture/windows-arm64-roadmap.md).
check-msvc:
	cargo check $(MSVC_CHECKABLE) --all-targets --target x86_64-pc-windows-msvc
	cargo check $(MSVC_CHECKABLE) --all-targets --target aarch64-pc-windows-msvc

# The DLL really links (lto, panic=unwind) and exports the four COM entry
# points unmangled — what regsvr32 will look for. mingw's objdump reads the
# PE export table; the names must appear exactly, so a renamed or `#[no_mangle]`
# -less export fails here rather than on the user's machine.
DLL_GNU := target/x86_64-pc-windows-gnu/release/TaigiKeyboard.dll
check-dll:
	cargo build -p taigi-windows-tsf --release --target x86_64-pc-windows-gnu
	@for symbol in DllGetClassObject DllCanUnloadNow DllRegisterServer DllUnregisterServer; do \
		x86_64-w64-mingw32-objdump -p $(DLL_GNU) | grep -qw "$$symbol" || { echo "missing export: $$symbol"; exit 1; }; \
	done
	@echo "exports OK: $(DLL_GNU)"

# The settings crate on the target that ships: the box (ssh), pushed HEAD.
# It is also the ONLY place the settings exe links — its UI is WinUI 3, and
# `windows-reactor-setup` refuses every target but MSVC, so there is no gnu
# exe to build any more (the old `check-exe` went with eframe at W17-C).
check-box:
	VERBOSE=$(if $(filter-out 0 false no,$(VERBOSE)),1,) bash scripts/check-box.sh

check: test check-gnu check-msvc check-dll check-box
	cargo fmt -- --check

# Plain `cargo fmt`, never `--all`: `--all` also formats path dependencies, i.e.
# the engine crates, which carry pre-existing rustfmt drift that is not ours.
fmt:
	cargo fmt

lint:
	cargo clippy --workspace --all-targets -- -D warnings

build:
	cargo build --release --target x86_64-pc-windows-msvc

# The development install, counterpart of the macOS Makefile's install/
# uninstall/reload: registers the build tree in place rather than installing
# into Program Files. Elevated, because regsvr32 writes HKLM. `install` builds
# for itself instead of depending on `build`: it has to unregister and set the
# loaded dll aside FIRST, or the linker cannot replace it.
DEV_INSTALL := powershell -NoProfile -ExecutionPolicy Bypass -File scripts/install-dev.ps1

install:
	$(DEV_INSTALL) install

uninstall:
	$(DEV_INSTALL) uninstall

reload:
	$(DEV_INSTALL) reload

# The whole release on a Windows machine (Git Bash): docs/architecture/windows-release.md.
release:
	bash scripts/release-app.sh --force --publish $(RELEASE_FLAGS)

clean:
	cargo clean
