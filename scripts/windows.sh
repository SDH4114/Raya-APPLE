#!/bin/bash
# Builds the Windows program on a Mac: scripts/windows.sh. The result is in dist/windows.
# scripts/windows.sh test builds the tests instead and prints where they are, to run on Windows or in CrossOver.
# Needs: brew install mingw-w64 cmake shaderc vulkan-headers spirv-headers; rustup target add x86_64-pc-windows-gnu
set -euo pipefail
cd "$(dirname "$0")/.."
target=x86_64-pc-windows-gnu tool=x86_64-w64-mingw32
export PATH="$HOME/.cargo/bin:$PATH" RUSTUP_TOOLCHAIN=stable CARGO_TARGET_DIR="$PWD/target/windows"

# ggml, on its own: it leaves out the "lib" that Rust looks for on this target, and needs Vulkan's part of the system.
# TRANSCRIBE_DIR can name one that was built before.
if [[ -z "${TRANSCRIBE_DIR:-}" ]]; then
    brew="$(brew --prefix)"
    ggml="$CARGO_TARGET_DIR/ggml"
    source="$(cargo metadata --format-version 1 --filter-platform "$target" |
            python3 -c 'import json, os, sys; print(*[os.path.dirname(p["manifest_path"]) for p in json.load(sys.stdin)["packages"] if p["name"] == "transcribe-cpp-sys"])')"
    if [[ "$(cat "$ggml/ready" 2>/dev/null)" != "$(basename "$source")" ]]; then
        mkdir -p "$ggml"
        : > "$ggml/none.a"
        # - Any processor since 2013, whatever this one is.
        # - GCC doesn't keep the stack aligned the way AVX's aligned moves want it on Windows, and programs crash; unaligned
        #   ones are as fast.
        # - Without the paths of this computer.
        flags="-Wa,-muse-unaligned-vector-move -ffile-prefix-map=$HOME=~"
        cmake -S "$source" -B "$ggml/build" -Wno-dev \
            -DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=x86_64 -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$ggml" \
            -DCMAKE_C_COMPILER="$tool-gcc" -DCMAKE_CXX_COMPILER="$tool-g++" -DCMAKE_C_FLAGS="$flags" -DCMAKE_CXX_FLAGS="$flags" \
            -DTRANSCRIBE_INSTALL=ON -DTRANSCRIBE_BUILD_TESTS=OFF -DTRANSCRIBE_BUILD_EXAMPLES=OFF -DTRANSCRIBE_BUILD_TOOLS=OFF \
            -DTRANSCRIBE_BUILD_SHARED=OFF -DTRANSCRIBE_USE_OPENMP=OFF -DTRANSCRIBE_USE_SYSTEM_BLAS=OFF -DTRANSCRIBE_VULKAN=ON \
            -DGGML_NATIVE=OFF -DGGML_SSE42=ON -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON \
            -DVulkan_INCLUDE_DIR="$brew/include" -DVulkan_LIBRARY="$ggml/none.a" -DVulkan_GLSLC_EXECUTABLE="$brew/bin/glslc" \
            -DSPIRV-Headers_DIR="$brew/share/cmake/SPIRV-Headers"
        cmake --build "$ggml/build" --target install --parallel "$(sysctl -n hw.ncpu)"
        for library in "$ggml"/lib/*.a; do
            name="$(basename "$library")"
            [[ "$name" == lib* ]] || mv "$library" "$ggml/lib/lib$name"
        done
        # What it wants from vulkan-1.dll, loaded only when first used: a computer without the DLL can still run Raya.
        { echo 'LIBRARY vulkan-1.dll'; echo EXPORTS; "$tool-nm" -u "$ggml/lib/libggml-vulkan.a" | sed -nE 's/^ +U (vk[A-Z][A-Za-z0-9]*)$/\1/p' | sort -u; } > "$ggml/vulkan.def"
        "$tool-dlltool" -d "$ggml/vulkan.def" -y "$ggml/lib/libvulkan-1.a"
        basename "$source" > "$ggml/ready"
    fi
    export TRANSCRIBE_DIR="$ggml"
fi

export CC_x86_64_pc_windows_gnu="$tool-gcc" CXX_x86_64_pc_windows_gnu="$tool-g++" AR_x86_64_pc_windows_gnu="$tool-ar"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$tool-gcc"
# No libraries of the compiler's own to ship. C++'s comes last, as ggml needs it.
export CFLAGS_x86_64_pc_windows_gnu="-ffile-prefix-map=$HOME=~" CXXFLAGS_x86_64_pc_windows_gnu="-ffile-prefix-map=$HOME=~"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="--remap-path-prefix=$HOME=~ -C target-feature=+crt-static -C link-arg=-static -C link-arg=-Wl,--start-group,-l:libstdc++.a,-l:libpthread.a,-lmingwex,-lmsvcrt,-lkernel32,--end-group"
if [[ "${1:-}" == test ]]; then
    cargo clippy --release --target "$target" --workspace --bins --lib -- -D warnings
    exec cargo test --release --no-run --target "$target" --workspace --bins --lib
fi

mkdir -p dist/windows
cargo build --release --target "$target" -p raya
cp "$CARGO_TARGET_DIR/$target/release/raya.exe" dist/windows/Raya.exe
cp "$CARGO_TARGET_DIR/$target/release/raya-cli.exe" dist/windows/
# What shows the page; the browser itself is part of Windows 11.
cp "$(find "$CARGO_TARGET_DIR/$target/release/build" -path '*/x64/WebView2Loader.dll' | head -1)" dist/windows/
cp LICENSE dist/windows/LICENSE.txt
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
(cd dist/windows && zip -q -FS "../Raya-$version-windows.zip" Raya.exe raya-cli.exe WebView2Loader.dll LICENSE.txt)
ls -lh "dist/Raya-$version-windows.zip"
