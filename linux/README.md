# Linux input method

TaigiKeyboard for Linux: a Fcitx5 addon (primary) and an IBus engine (second)
over one Rust core, plus a GTK 4 / libadwaita settings window, over the
desktop-shared crates in `../desktop` and the engine in `../engine`. Design record and phase
table: `docs/architecture/linux-roadmap.md`.

## Layout

| Crate | Kind | Role |
|---|---|---|
| `crates/taigi-linux-platform` | lib, pure, host-testable | XDG paths + install prefix, IBus key event → `KeyEventSnapshot`, settings launcher, session locale. |
| `crates/taigi-linux-core` | lib, pure | The framework-independent half: runtime (settings, stores, lexicon, coordinator), raw key entry, launches and the menu over `taigi-desktop-core::session` (the key path, the `Emit` list both shells replay, the candidate page model). |
| `crates/taigi-linux-ffi` | staticlib (the one crate overriding the workspace's `unsafe_code = "forbid"`) | The C ABI (`include/taigikeyboard.h`) the Fcitx5 addon calls: opaque runtime / engine handles, a key in, a reply of effects out. |
| `fcitx5/` | C++ addon `libtaigikeyboard.so` (CMake) | The Fcitx5 shell: `InputMethodEngineV3` over the C ABI — client preedit, commit, candidate list, status area. Built only on Linux (`make build-fcitx5`) and in CI. |
| `crates/taigikeyboard-ibus` | bin `ibus-engine-taigikeyboard` | The IBus shell: bus discovery, `org.freedesktop.IBus.Factory` + `Engine` objects (zbus), hand-serialised IBus wire types, replaying `taigi-linux-core`. |
| `crates/taigikeyboard-popup` | lib + bin `taigikeyboard-popup` | The candidate window and the mini keyboard both shells spawn (protocol and layout in the lib; the binary is the X11 windows). `default-features = false` keeps the windowing crates out of the engine cross build. |
| `crates/taigikeyboard-settings` | lib + bin `taigikeyboard-settings` | The settings window (GTK 4 + libadwaita): General / Appearance / Shortcuts / Dictionary Sources (with its pinned search) / Custom Dictionary / Learning Records (+ unlisted About); `tests/panes.rs` mounts the whole window. |
| `data/taigikeyboard.xml.in` | component XML | What ibus-daemon reads to know the engine exists (`make component` renders the prefix). |
| `po/*.po` | gettext catalogs | The engine name IBus and GNOME show per locale (`make catalogs`, needs `msgfmt`). |
| `data/tw.taigikeyboard.Settings.desktop`, `data/icons/` | launcher entry + hicolor icons | The settings window in the app grid; the icons are generated with the other desktops' by `tools/desktop/make-app-icon.swift`. |
| `packaging/control.in`, `packaging/taigikeyboard.spec.in`, `packaging/PKGBUILD.in` (+ `shlibdeps-control`, `copyright-header`) | Debian control, RPM spec, Arch PKGBUILD templates | `make deb` / `make rpm` / `make arch` pack the same install layout (`docs/architecture/linux-release.md`). |

Behaviour oracle: [`../docs/contributing/windows-guidelines.md`](../docs/contributing/windows-guidelines.md)
§ desktop-core is the behaviour oracle; the Windows port (`../windows`) is the
shell-code precedent.

## Working without a Linux machine

```sh
make check          # from linux/: i18n check + native tests + clippy + cross build + fmt
```

Prerequisites on macOS: `brew install gtk4 libadwaita pkgconf`, `mise install` at the
repository root for `zig` and `cargo-zigbuild`,
`rustup target add x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu` (the
toolchain file does it on first use). `zbus` and gtk4-rs both build natively on the Mac, so every crate
is clippy-checked here; `make check-target` cross-builds the engine binary
for both shipping targets (x86_64, aarch64) through `cargo zigbuild`. These gates prove the code
compiles; they do not prove behaviour. The CI job
(`.github/workflows/linux-build.yml`, nightly and on manual dispatch — not per
pull request) adds a real Ubuntu build, the test run
and an `ibus-daemon` smoke; real-device dogfood owns the rest.

## System packages

Build dependencies, as the CI jobs in `.github/workflows/linux-build.yml`
install them (plus Rust from rustup and protoc 36.2, the `mise.toml` pin — `mise install` at the
repository root):

```sh
# Ubuntu / Debian
sudo apt-get install ibus dbus-daemon xvfb libgtk-4-dev libadwaita-1-dev pkg-config \
  fcitx5 fcitx5-modules-dev extra-cmake-modules cmake ninja-build dpkg-dev desktop-file-utils gettext

# Fedora
sudo dnf install git gcc gcc-c++ make cmake ninja-build extra-cmake-modules fcitx5-devel \
  gtk4-devel libadwaita-devel pkgconf-pkg-config rpm-build unzip findutils gettext

# Arch
sudo pacman -S --needed base-devel git cmake ninja extra-cmake-modules fcitx5 gtk4 \
  libadwaita pkgconf unzip rustup gettext
```

`xvfb`, `dbus-daemon` and `ibus` are only for the smoke tests; `dpkg-dev`,
`rpm-build` are only for packaging.

## On a Linux machine

```sh
make build                       # cargo build --release
sudo make install PREFIX=/usr    # both shells, their registration files, dictionaries, the settings launcher
fcitx5 -r                        # and/or: ibus restart
make deb                         # or: the .deb, from the same install layout (target/taigikeyboard_<version>_<arch>.deb, the host architecture)
```

Then add 台語齒盤 (TaigiKeyboard under an English or Japanese locale; listed under "Multilingual" in Fcitx5, "Multiple languages" in IBus) in `fcitx5-configtool` (Fcitx5) or the desktop's input-source settings (IBus).

On GNOME under Wayland, use IBus — GNOME's own framework. GNOME gives Fcitx5
only window-relative caret coordinates from a Wayland app (the GTK module sets
`RelativeRect`), and tells no other process where that window sits, so the
candidate window cannot be placed under the caret: it lands over the text
field. Fcitx5's own panel has the same limit; upstream's answer is the Kimpanel
GNOME Shell extension, which draws Fcitx5's list instead of this candidate
window. On an X11 session (the dogfood setup: KDE Plasma on X11) apps report
screen coordinates, and Fcitx5 places the window under the caret.

Packaged installs, per-distribution paths and where user data lives:
[`../docs/INSTALL.md`](../docs/INSTALL.md) § Linux and
[`../docs/architecture/linux-release.md`](../docs/architecture/linux-release.md).

For a development tree, `TAIGIKEYBOARD_DATA_DIR=<repo root>/assets` points the
engine at the repository's own `assets/dictionaries/` without installing them;
`RUST_LOG=debug` on the engine process logs every key's intent.
`make uninstall` leaves the user's config and data directories alone.
