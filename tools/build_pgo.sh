#!/bin/sh
# Host-only optimized export. Train on verified replays, never on benchmark timings.
set -eu
umask 077
unset RETROFLUX_LAB
if [ -n "${RUSTFLAGS:-}${CARGO_ENCODED_RUSTFLAGS:-}${CARGO_TARGET_DIR:-}${CARGO_BUILD_TARGET:-}" ]; then
    echo 'PGO requires the default host build, target directory and Rust flags' >&2
    exit 2
fi
host=$(rustc -vV | awk '/^host:/ {print $2}')
merge="$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-profdata"
if [ ! -x "$merge" ]; then
    echo 'Install the active compiler’s llvm-tools-preview component first' >&2
    exit 2
fi
mkdir -p target
dir=$(mktemp -d "$PWD/target/pgo.XXXXXXXX")
mkdir "$dir/train" "$dir/build"
echo "PGO artifacts: $dir"

build() {
    cargo build --locked --release --workspace
}
# Use Cargo's encoded form so checkout paths containing spaces are one flag.
# Keep any instrumented build-script executions out of the training corpus.
trap 'build || echo "Restore the ordinary export with mise run build:export" >&2' EXIT
LLVM_PROFILE_FILE="$dir/build/%m.profraw" CARGO_ENCODED_RUSTFLAGS="-Ctarget-cpu=native$(printf '\037')-Cprofile-generate=$dir/build" build
for suite in mvs-pilot-04 neodrift-pilot-02 kof97-pilot-02 blazstar-pilot-02 sonicwi2-pilot-01 wjammers-pilot-01; do
    LLVM_PROFILE_FILE="$dir/train/%m.profraw" sh tools/lab.sh --local retroflux.local.toml \
        suite run --suite "$suite" --json > "$dir/$suite.json"
done
"$merge" merge -o "$dir/merged.profdata" "$dir/train"/*.profraw
CARGO_ENCODED_RUSTFLAGS="-Ctarget-cpu=native$(printf '\037')-Cprofile-use=$dir/merged.profdata" build
trap - EXIT
