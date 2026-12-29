#!/bin/sh
# Builds zeroemu.exe, its unit tests and the x86_64 guests on a Mac, into
# target/windows: a folder to copy to a Windows PC, which then needs neither Rust nor
# Visual Studio. test-windows.ps1 there runs them.
# With --zip, builds only the release's download instead,
# target/windows/zeroemu-<version>-x86_64-pc-windows.zip (docs/WINDOWS.md is its guide).
#
# Needs llvm-mingw (https://github.com/mstorsjo/llvm-mingw/releases, the ucrt-macos
# one), unpacked anywhere, with its bin folder in LLVM_MINGW or on PATH.
set -e
cd "$(dirname "$0")/.."
case "${1:-}" in
    ""|--zip) ;;
    *) echo "usage: scripts/build-windows.sh [--zip]" >&2; exit 2 ;;
esac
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
# The icon and version Explorer shows, linked in as an object file.
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
x86_64-w64-mingw32-windres -D "VERSION=\\\"$VERSION\\\"" -D "VERSION_NUMBERS=$(echo "$VERSION" | tr . ,),0" \
    -I packaging/windows -O coff packaging/windows/zeroemu.rc "$OUT/zeroemu.res.o"
CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS="$CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS -Clink-arg=$PWD/$OUT/zeroemu.res.o"
cargo build --release --locked --target "$TARGET"
if [ "${1:-}" = --zip ]; then
    name=zeroemu-$VERSION-x86_64-pc-windows.zip
    stage=$(mktemp -d)
    trap 'rm -rf "$stage"' EXIT
    cp "target/$TARGET/release/zeroemu.exe" "$stage/"
    # As .txt with Windows' line ends, for Notepad. The MinGW-w64 runtime inside
    # zeroemu.exe asks that copies carry its notices.
    runtime=$(dirname "$(command -v x86_64-w64-mingw32-clang)")/../x86_64-w64-mingw32/share/mingw32/COPYING.MinGW-w64-runtime.txt
    crlf() {
        awk -v "version=$VERSION" '{ sub(/\r$/, ""); gsub(/@VERSION@/, version); printf "%s\r\n", $0 }' "$1" > "$stage/$2"
        [ -s "$stage/$2" ] || { echo "$1 is empty" >&2; exit 1; }
    }
    crlf packaging/windows/README.txt README.txt
    crlf LICENSE LICENSE.txt
    crlf NOTICE NOTICE.txt
    crlf "$runtime" LICENSE-MinGW-w64-runtime.txt
    rm -f "$OUT/$name"
    (cd "$stage" && zip -q -X "$OLDPWD/$OUT/$name" zeroemu.exe README.txt LICENSE.txt NOTICE.txt LICENSE-MinGW-w64-runtime.txt)
    echo "built $OUT/$name"
    exit
fi
TESTS=$(cargo test --release --locked --no-run --target "$TARGET" 2>&1 | sed -n 's/^ *Executable .*(\(.*\.exe\))$/\1/p')
[ -f "$TESTS" ] || { echo "the unit tests didn't build"; exit 1; }
scripts/build-guests.sh >/dev/null
cp "target/$TARGET/release/zeroemu.exe" "$OUT/"
cp "$TESTS" "$OUT/zeroemu-tests.exe"
cp target/guest/*_x86_64 "$OUT/guest/"
cp scripts/test-windows.ps1 "$OUT/"
echo "$OUT is ready. On the PC, in that folder:"
echo '  powershell -ExecutionPolicy Bypass -File test-windows.ps1 -Exe zeroemu.exe -Guests guest -UnitTests zeroemu-tests.exe'
