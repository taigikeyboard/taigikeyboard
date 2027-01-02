#!/usr/bin/env bash
# Builds the input method the typing latency limits come from, the newest
# release of RIME with the newest rime-phah-taibun scheme, into the folder it is
# given (default desktop/target/rime): lib/, the scheme deployed in rime/, the
# timing program, `version` and, for the page, docs/. Ubuntu only: librime has
# no Linux release to download. tools/typing_latency.py --platform rime | rime-ui
# runs the result.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
out="${1:-$here/../../desktop/target/rime}"
mkdir -p "$out/src"
out="$(cd "$out" && pwd)"
src="$out/src"

# checkout FOLDER REPOSITORY REVISION
checkout() {
  git init -q "$src/$1"
  git -C "$src/$1" fetch -q --depth 1 "https://github.com/$2" "$3"
  git -C "$src/$1" checkout -q FETCH_HEAD
  echo "$2 $(git -C "$src/$1" rev-parse HEAD)"
}

# newest_tag REPOSITORY: its highest plain version, no moving or test tag.
newest_tag() {
  git ls-remote --tags --refs "https://github.com/$1" | sed 's|.*refs/tags/||' | grep -E '^v?[0-9]+(\.[0-9]+)+$' | sort -V | tail -1
}
# One assignment a line: a failed lookup must stop the script, and `set -e` sees
# only the last one of a line.
librime="$(newest_tag rime/librime)"
scheme="$(newest_tag soanseng/rime-phah-taibun)"
echo "RIME $librime, rime-phah-taibun $scheme" | tee "$out/version"
checkout librime rime/librime "$librime"
# The plugins of librime's own releases, which take their newest commits too.
checkout librime/plugins/lua hchunhui/librime-lua HEAD
checkout librime/plugins/octagram lotem/librime-octagram HEAD
checkout librime/plugins/predict rime/librime-predict HEAD
checkout phah-taibun soanseng/rime-phah-taibun "$scheme"
# The schemes it looks other readings up in, and what they share.
checkout prelude rime/rime-prelude HEAD
checkout essay rime/rime-essay HEAD
checkout stroke rime/rime-stroke HEAD
checkout terra-pinyin rime/rime-terra-pinyin HEAD
checkout bopomofo rime/rime-bopomofo HEAD

cmake -S "$src/librime" -B "$src/build" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$out" \
  -DCMAKE_INSTALL_LIBDIR=lib -DBUILD_TEST=OFF -DENABLE_LOGGING=OFF -DBUILD_MERGED_PLUGINS=ON
cmake --build "$src/build" --target install

# As the scheme's own installer lays it out in the user's folder.
mkdir -p "$out/rime"
for folder in prelude essay stroke terra-pinyin bopomofo; do
  find "$src/$folder" -maxdepth 1 \( -name '*.yaml' -o -name '*.txt' \) -exec cp {} "$out/rime/" \;
done
cp -R "$src/phah-taibun/schema/." "$src/phah-taibun/lua" "$src/phah-taibun/opencc" "$src/phah-taibun/rime.lua" "$out/rime/"
rm -rf "$out/docs"
cp -R "$src/phah-taibun/docs" "$out/docs"

cc -O2 -Wall -Wextra -I "$out/include" "$here/main.c" -L "$out/lib" -lrime -Wl,-rpath,"$out/lib" -o "$out/typing_latency"
"$out/typing_latency" deploy "$out/rime"
