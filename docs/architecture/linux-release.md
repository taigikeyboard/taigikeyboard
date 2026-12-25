# Linux release — `.deb` / `.rpm` / Arch packages on the desktop draft, distro-managed after that

> **Type**: Reference (living)
> **Keywords**: `linux`, `release`, `deb`, `dpkg-deb`, `Fcitx5`, `IBus`, `desktop train`
> **Related**: desktop-release.md (the shared flow), linux-roadmap.md (L10 / L11), windows-release.md (the sibling half)

How the Linux half of a desktop version ships. The shared flow — one draft
release `desktop-<version>` for every desktop platform, published on the 5th
after the maintainer's approval — is `desktop-release.md`; installing one as a user is
[`docs/INSTALL.md` § Linux](../INSTALL.md#linux). This file is only what the
Linux artifact is and how it is built.

## The artifacts

Five packages — three x86_64, and the `.deb` and `.rpm` again for arm64 —
each with its `.sha256`, attached to the `desktop-<version>` draft beside the
macOS `.pkg` and the Windows `.exe`:

| Asset | For | Built on |
|---|---|---|
| `taigikeyboard_<version>_amd64.deb` | Ubuntu 24.04+ / Debian 13+ / Mint 22+ / Pop!_OS 24.04+ | `ubuntu-24.04` runner |
| `taigikeyboard_<version>_arm64.deb` | Ubuntu 24.04+ / Debian 13+ on arm64 | `ubuntu-24.04-arm` runner |
| `taigikeyboard-<version>-1.x86_64.rpm` | Fedora 44+ | `fedora:44` container |
| `taigikeyboard-<version>-1.aarch64.rpm` | Fedora 44+ on aarch64 | `fedora:44` container on the Arm runner |
| `taigikeyboard-<version>-1-x86_64.pkg.tar.zst` | Arch Linux and its rolling derivatives (`pacman -U`) | `archlinux:latest` container |

The floor is the settings window's GTK 4.12 / libadwaita 1.5: Ubuntu 22.04 and
Debian 12 ship older ones and are not targeted. Flatpak / Snap / AppImage are
not offered — an IME's addon and engine have to be registered with the host's
Fcitx5 / IBus, which a sandboxed or self-contained bundle cannot do. The
AUR `taigikeyboard` split packages (`fcitx5-` / `ibus-taigikeyboard`) are
community-maintained, built from the tagged source; this project does not
maintain them.

All five are packed from the SAME `make install PREFIX=/usr` recipe into a
staging root — no second build inside rpmbuild or makepkg. One package holds
both shells (Debian and Fedora pick the framework through `fcitx5 | ibus`;
pacman has no alternatives, so Arch requires `fcitx5`). For downstream split
packages, `make install` is the sum of `install-common` (settings window,
dictionaries, icons, typefaces, licence texts), `install-ibus` and
`install-fcitx5`; `INSTALL_FONTS=0` leaves out the typefaces, their OFL text
and the `copyright` header's sentence about them. `deb` / `rpm` / `arch`
refuse `INSTALL_FONTS=0` — their metadata names the typefaces. Shared paths:

| Path | What |
|---|---|
| `/usr/lib/<multiarch>/fcitx5/libtaigikeyboard.so` + `/usr/share/fcitx5/{addon,inputmethod}/taigikeyboard.conf` | The Fcitx5 addon (primary) and its registration (`Library=export:libtaigikeyboard` → that file); the library dir is each distribution's own through CMake's `GNUInstallDirs` (`lib/x86_64-linux-gnu`, `lib64`, `lib`) |
| `/usr/share/ibus/component/taigikeyboard.xml` | The IBus engine's component registration; its `<exec>` is rendered from the same `LIBEXECDIR` the engine is installed under |
| `/usr/share/locale/{en,ja,zh}/LC_MESSAGES/taigikeyboard.mo` | The engine name IBus and GNOME show under those locales |
| `/usr/bin/taigikeyboard-settings` + `/usr/share/applications/tw.taigikeyboard.Settings.desktop` + `/usr/share/icons/hicolor/*/apps/taigikeyboard.png` | The GTK 4 / libadwaita settings window, its launcher entry and icon |
| `/usr/share/taigikeyboard/dictionaries/*` | The dictionary artifacts the engine reads at first key |

### Paths per distribution

Three things follow each distribution's own practice, selected by
`make install LAYOUT=debian|fedora|arch` (`linux/Makefile`; `debian` is the
default and what a source install uses):

| | Debian / Ubuntu (`.deb`) | Fedora (`.rpm`) | Arch |
|---|---|---|---|
| IBus engine (a helper only `ibus-daemon` runs), where the distribution's own `ibus-chewing` / `ibus-anthy` put theirs | `/usr/libexec/ibus-engine-taigikeyboard` | `/usr/libexec/ibus-engine-taigikeyboard` | `/usr/lib/ibus/ibus-engine-taigikeyboard` (Arch's IBus libexecdir; the guideline forbids `/usr/libexec`) |
| The four bundled typefaces (fontconfig fallbacks, roadmap L4) | `/usr/share/fonts/{truetype,opentype}/taigikeyboard/` | `/usr/share/fonts/taigikeyboard/` | `/usr/share/fonts/taigikeyboard/` |
| Licence texts | `/usr/share/doc/taigikeyboard/copyright`: header (Apache-2.0 → `/usr/share/common-licenses`) + NOTICE + `THIRD_PARTY_LICENSES.md` + OFL + `dictionary/LICENSE` | `/usr/share/licenses/taigikeyboard/`: `LICENSE`, `NOTICE`, `THIRD_PARTY_LICENSES.md`, `fonts-OFL-1.1.txt`, `dictionary-LICENSE` (`%license`) | Same directory and files minus `LICENSE` (Apache-2.0 is in the `licenses` package) |
| Guideline | Policy §12.5 (`copyright`), FHS 3.0 (`/usr/libexec`), Fonts/PackagingPolicy | Packaging Guidelines (`%license`), Fonts Policy | Arch package guidelines ("Avoid `/usr/libexec`"), font package guidelines |

Fedora's Fonts Policy also discourages typefaces bundled inside an
application package; they stay bundled, so `𧉟` never
renders as tofu, with only the path following the guideline. Moving the
engine is a file move within one package: an upgrade replaces the file and
the component XML together; IBus reads the new `<exec>` at its next start
(`ibus restart` or a new session), as after any upgrade.

`Depends: fcitx5 | ibus, fontconfig` (its dpkg trigger caches the bundled typefaces) plus what the three binaries link, versioned, from
`dpkg-shlibdeps` at pack time (`linux/packaging/control.in`, `@SHLIBS@`) — GTK
4.14, libadwaita 1.5, GLib 2.80 on Ubuntu 24.04, the runner that builds it.
Built and checked in CI on Ubuntu 24.04 (compile, `ibus-daemon` smoke, the
package's contents and the addon file name); installing and typing with it on
a real desktop is dogfood item S74. A `.deb` installed by hand adds no apt
source: a newer version is another download.

User data is never in the package: `~/.config/taigikeyboard/settings.json` and
`~/.local/share/taigikeyboard/*.db` survive `apt remove`.

## How it is built

`make -C linux deb` on a Linux machine (or the CI runner):

1. `make install PREFIX=/usr LAYOUT=debian DESTDIR=target/deb/root` — the ONE install
   layout, so the package and a source install cannot drift (both shells,
   the registration files, the dictionaries, the desktop entry, the icons).
2. `packaging/control.in` rendered with the version from `linux/Cargo.toml`
   (moved by `make version-desktop YYYY.M.P` with the other two desktops, and
   held to their number by `release_notes.py check-versions --train desktop`) and
   the `Depends` `dpkg-shlibdeps` computes over the settings window, the IBus
   engine and the Fcitx5 addon.
3. `dpkg-deb --build --root-owner-group`. No `cargo-deb`: it would carry a
   second copy of the asset list. No maintainer scripts: the hicolor icon
   cache is refreshed by the theme package's own dpkg trigger, and Fcitx5 /
   IBus are restarted in the user's session (`fcitx5 -r`, `ibus restart`),
   never from root.

The Fcitx5 addon is C++ over the Rust C ABI and compiles only on Linux
(`linux-roadmap.md` L1); the Mac only syntax-checks it (`make -C linux check-cpp`).
That is why the package is built on the GitHub-hosted runner, never on the
maintainer's Mac.

### The Fedora and Arch packages

- `make -C linux rpm` (on Fedora): `packaging/taigikeyboard.spec.in` copies the
  staged root into the buildroot; rpm's ELF scan writes the library
  `Requires` (the dpkg-shlibdeps of this format) beside `(fcitx5 or ibus)` and
  `fontconfig`. No `%{?dist}` in `Release`, so the asset name is fixed.
- `make -C linux arch` (on Arch, non-root — makepkg refuses root):
  `packaging/PKGBUILD.in` copies the staged root into `$pkgdir`. pacman has no
  alternative dependencies, so `fcitx5` is required (the addon links
  `libFcitx5Core`) and `ibus` is optional. Arch is rolling: a package built
  against one Fcitx5 may need a rebuild after its ABI moves.

CI installs each of the three — and the arm64 `.deb` / aarch64 `.rpm` — into a FRESH container of its distribution
(`install-check`, one matrix, the same checks for every format — no build
dependency around to hide a missing runtime one): files in place, every
linked library resolved, `ibus-daemon` spawning the engine from the installed
component, Fcitx5 listing the input method and loading the addon (it is
`OnDemand`; the check asks for it over D-Bus `GetConfig`), fontconfig listing
the bundled typefaces and an existing hicolor icon cache naming the icon.
That is packaging proof only; typing on a real desktop is S74.

## Staging and publishing

`.github/workflows/linux-build.yml` is the Linux half of a desktop release,
the way `windows-build.yml` is the Windows half:

- It runs when the monthly train or the nightly channel (`desktop-nightly.yml`)
  calls it, and on `workflow_dispatch` — never per pull request: the pre-PR gate for a Linux
  change is `make linux-check` locally (or a manual dispatch). Every run
  builds the three packages and keeps them as workflow artifacts (`linux-deb`,
  `linux-rpm`, `linux-arch`) — plus the arm64 `.deb` and aarch64 `.rpm` from the
  `ubuntu-24.04-arm` runner (`linux-deb-arm64`, `linux-rpm-arm64`) — checks the expected paths are inside the `.deb`,
  that the addon file is the one the `.conf` names, and the desktop entry
  (`desktop-file-validate`). Nothing reaches a draft; the build job can only
  read.
- The monthly cut (`desktop-train.yml`) calls it, and `tools/release/stage-desktop.sh`
  (`make desktop-patch PLATFORM=linux`, `make desktop-release`) dispatches it on `main`
  beside the other platforms' runs, with the staged commit as `source_sha`, and waits;
  every job checks out that commit; the `attach` job (the only one that can
  write) runs only with a `source_sha`, refuses a published release
  or a draft targeting another commit, and uploads the five packages (x86_64 and arm64 `.deb` /
  `.rpm`, the Arch `.pkg.tar.zst`), each with its `.sha256`, to the
  `desktop-<version>` draft `stage-desktop.sh` created — never
  over an asset already there. A dispatch from any other ref, or without
  `source_sha`, only builds; the train passes `build_only` on a dry run. The build job also checks the package's control
  `Version` / `Architecture` and that the build rewrote nothing tracked
  (`Cargo.lock` included — `make version-desktop` refreshes the members'
  versions in it).

Publishing: `desktop-release.md`. No signing: a `.deb`
downloaded from the project page is verified by its `.sha256`, as the unsigned
Windows channel is; there is no apt repository with its own key.

## No in-app update

Linux packages are updated by the package manager (`linux-roadmap.md` L10):
an input method is a system package, and one that checks for its own updates
works against the distribution that packages it. The input method checks for
nothing, manually or automatically; the General pane shows the running version
and a Download link to taigikeyboard.tw, the panel menu has no Check for Updates row, the
`update*` settings keys stay unwritten and `taigi-desktop-update` is not linked
(no TLS stack in the package). The announcement (`tools/release/announce-release.sh`)
still writes `_data/linux_release.json`, `_data/linux_rpm_release.json`,
`_data/linux_arch_release.json` and the arm64 `_data/linux_arm64_release.json`
/ `_data/linux_rpm_arm64_release.json` (version, download URL, `sha256`, release page)
in the same website commit as the other platforms — the landing page's Linux
buttons read them — but there is no appcast and nothing to poll. A release
missing one format leaves that file on its previous version, so the site
splits the Linux button into three only when all three name the same tag, and
adds each arm64 button only when its file names that tag too. The
website shows that button only while its `enable_linux_download` is `true`;
that switch hides the entry point, not the asset, which is public the moment
the release is published.
