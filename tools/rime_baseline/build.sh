#!/usr/bin/env bash
# Builds the input method the typing latency limits come from, RIME with the
# rime-phah-taibun scheme, into the folder it is given (default
# desktop/target/rime): lib/, the scheme deployed in rime/, the timing program
# and, for the page, docs/. Ubuntu only: librime has no Linux release to
# download. tools/typing_latency.py --platform rime | rime-ui runs the result.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
out="${1:-$here/../../desktop/target/rime}"
mkdir -p "$out/src"
out="$(cd "$out" && pwd)"
src="$out/src"

# checkout FOLDER REPOSITORY COMMIT
checkout() {
  git init -q "$src/$1"
  git -C "$src/$1" fetch -q --depth 1 "https://github.com/$2" "$3"
  git -C "$src/$1" checkout -q FETCH_HEAD
}

checkout librime rime/librime aca772d993f3cf6a5f51e1db03e33cfa1b58cd93 # 1.19.0
# The plugins of librime's own releases, at their commits of that day.
checkout librime/plugins/lua hchunhui/librime-lua 40a921789af817afbd8691a2f2a08b63812f1cc0
checkout librime/plugins/octagram lotem/librime-octagram 57d18b9f58e5284bd891d559f6bdd16cf60341e9
checkout librime/plugins/predict rime/librime-predict 920bd41ebf6f9bf6855d14fbe80212e54e749791
checkout phah-taibun soanseng/rime-phah-taibun 299425e8426bbbc48df7ea0bf8d5b8d9f91104df # v1.2.4
# The schemes it looks other readings up in, and what they share.
checkout prelude rime/rime-prelude f84155789a78912f7b7dada7549618a7146345b7
checkout essay rime/rime-essay 231c194e114d0cdd33cb8efb436d31faac55b8bc
checkout stroke rime/rime-stroke f82e1d854e8bed022a743e6bbdeb798b6193ce07
checkout terra-pinyin rime/rime-terra-pinyin 9883eb491ee51be286767c48999a47b6749fdba6
checkout bopomofo rime/rime-bopomofo 03edcf12bc5bcabf79a876eefc849943e8323eda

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
