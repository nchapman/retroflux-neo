#!/bin/sh
# Build only from reviewed local repositories. No network, installation or execution.
set -eu
umask 077
if [ "$#" -ne 2 ]; then
    echo 'Usage: sh tools/build-reference.sh FBNEO_REPO RTC_GIST_REPO' >&2
    exit 2
fi
source_repo=$(cd "$1" && pwd -P)
patch_repo=$(cd "$2" && pwd -P)
cd "$(dirname "$0")/.."
upstream=88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab
gist=f36f3d31a03bbe5665a7b80129bf097aeab8d356
patch=0001-deterministic-neo-geo-rtc.patch
mkdir -p .retroflux
build=$(mktemp -d "$PWD/.retroflux/reference.XXXXXXXX")
cd "$build"
git -C "$patch_repo" show "$gist:$patch" > "$patch"
git -C "$patch_repo" show "$gist:license.txt" > license.txt
shasum -a 256 -c <<EOF
b226597042804ac9d7d48d6f9a63abe5b58ec66414e37db1084d3329a5570eae  $patch
96fca694dfe45cd8cc5cb68ab2c6e10efa1ec3d6d1660205a8be30d5dbce81ab  license.txt
EOF
git -C "$source_repo" worktree add --detach "$build/src" "$upstream"
cmp license.txt src/src/license.txt
git -C src apply --index --whitespace=error "../$patch"
make -C src/src/burner/libretro -j12 fbneo_libretro.dylib
cp src/src/burner/libretro/fbneo_libretro.dylib fbneo_rtc.dylib
printf 'Private verification build: .retroflux/%s/\n' "${build##*/}"
shasum -a 256 fbneo_rtc.dylib
