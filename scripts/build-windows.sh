#!/bin/sh
# Builds zeroemu.exe, its unit tests and the x86_64 guests on a Mac, into
# target/windows: a folder to copy to a Windows PC, which then needs neither Rust nor
# Visual Studio. test-windows.ps1 there runs them.
#
# Needs llvm-mingw (https://github.com/mstorsjo/llvm-mingw/releases, the ucrt-macos
# one), unpacked anywhere, with its bin folder in LLVM_MINGW or on PATH.
set -e
cd "$(dirname "$0")/.."
# After PATH's own: it has a clang too, and the guests are built with the Mac's.
PATH="$PATH${LLVM_MINGW:+:$LLVM_MINGW}"
command -v x86_64-w64-mingw32-clang >/dev/null || { echo "llvm-mingw isn't on PATH: set LLVM_MINGW to its bin folder"; exit 1; }
TARGET=x86_64-pc-windows-gnullvm
rustup target list --installed | grep -qx "$TARGET" || rustup target add "$TARGET"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang
# With the C runtime's libraries inside: the PC has no libunwind.dll.
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS="-Ctarget-feature=+crt-static"
OUT=target/windows
mkdir -p "$OUT/guest"
cargo build --release --locked --target "$TARGET"
TESTS=$(cargo test --release --locked --no-run --target "$TARGET" 2>&1 | sed -n 's/^ *Executable .*(\(.*\.exe\))$/\1/p')
[ -f "$TESTS" ] || { echo "the unit tests didn't build"; exit 1; }
scripts/build-guests.sh >/dev/null
cp "target/$TARGET/release/zeroemu.exe" "$OUT/"
cp "$TESTS" "$OUT/zeroemu-tests.exe"
cp target/guest/*_x86_64 "$OUT/guest/"
cp scripts/test-windows.ps1 "$OUT/"
echo "$OUT is ready. On the PC, in that folder:"
echo '  powershell -ExecutionPolicy Bypass -File test-windows.ps1 -Exe zeroemu.exe -Guests guest -UnitTests zeroemu-tests.exe'
