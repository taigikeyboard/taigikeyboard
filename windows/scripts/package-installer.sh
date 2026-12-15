#!/usr/bin/env bash
# Signs the binaries already staged in windows/.build/staging and compiles the
# signed installer from them. The `sign` job of windows-build.yml runs this on a
# machine that compiled nothing; a local build uses release-app.sh, which shares
# the steps (lib/packaging.sh).
#
#   WINDOWS_SIGNING_THUMBPRINT=<40 hex> bash windows/scripts/package-installer.sh

set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/identity.sh"
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/packaging.sh"

[[ -n "$SIGN_THUMBPRINT" ]] || fail "WINDOWS_SIGNING_THUMBPRINT names no certificate"
[[ -f "$STAGING_DIR/$SERVICE_DLL" ]] || fail "nothing staged in $STAGING_DIR"
# The staging area comes from another job: prove it is this commit's version.
require_version_info "$STAGING_DIR/$SERVICE_DLL"
require_packaging_tools
package_installer
echo "✓ $BUILT_EXE, signed by $SIGN_THUMBPRINT"
