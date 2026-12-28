#!/bin/bash
# Builds the Linux program: scripts/linux.sh. The result is dist/Raya-<version>-linux-<processor>.tar.gz.
# scripts/linux.sh test runs the tests instead; scripts/linux.sh run <command> runs something where it's built.
# PROCESSOR=x86_64 or aarch64 builds for that one; without it, for the kind this computer has.
# Works in Docker, on Ubuntu 22.04: what is built there runs on that and everything newer.
set -euo pipefail
cd "$(dirname "$0")/.."

case "${PROCESSOR:-$(uname -m)}" in
    x86_64) processor=x86_64 platform=linux/amd64 ;;
    aarch64 | arm64) processor=aarch64 platform=linux/arm64 ;;
    *) echo "PROCESSOR is x86_64 or aarch64"; exit 1 ;;
esac
image="raya-build:$processor"
docker build --quiet --platform "$platform" --tag "$image" - > /dev/null <<'IMAGE'
FROM ubuntu:jammy
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates curl git build-essential cmake pkg-config \
    libgtk-3-dev libwebkit2gtk-4.1-dev libasound2-dev
ENV CARGO_HOME=/work/cargo RUSTUP_HOME=/work/rustup CARGO_TARGET_DIR=/work/target PATH=/work/cargo/bin:/usr/bin:/bin
IMAGE

# Any processor since 2013, whatever this one is. Left alone, the speech library would be built for this very one.
flags="-DGGML_NATIVE=OFF"
[[ $processor == x86_64 ]] && flags+=" -DGGML_SSE42=ON -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON"

# Kept between builds: Rust itself, its packages and what was compiled.
work="$PWD/target/docker/$processor"
mkdir -p "$work" dist
inside() {
    docker run --rm --init --platform "$platform" --env TRANSCRIBE_CMAKE_ARGS="$flags" \
        --volume "$PWD:/raya" --volume "$work:/work" --workdir /raya "$image" bash -euo pipefail -c "$1"
}
inside 'cargo --version > /dev/null 2>&1 || curl -fsS https://sh.rustup.rs | sh -s -- -y --quiet --no-modify-path --profile minimal'
case "${1:-}" in
    test)
        inside 'rustup --quiet component add clippy && cargo clippy --release --workspace --all-targets -- -D warnings'
        inside 'cargo test --release --workspace'
        exit
        ;;
    run) shift; inside "$*"; exit ;;
esac

inside 'cargo build --release -p raya --bin raya'
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
folder="dist/linux-$processor/raya"
mkdir -p "$folder"
cp "$work/target/release/raya" crates/app/icons/raya.png LICENSE scripts/linux/raya.desktop scripts/linux/install.sh "$folder/"
archive="dist/Raya-$version-linux-$processor.tar.gz"
tar -czf "$archive" -C "dist/linux-$processor" raya
ls -lh "$archive"
