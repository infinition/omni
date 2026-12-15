#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
PORT="${1:-/dev/cu.usbmodem1101}"
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$PATH"
if [ -f "$HOME/export-esp.sh" ]; then
    # shellcheck disable=SC1090
    source "$HOME/export-esp.sh"
fi

echo "Building Omni OS release firmware..."
cd "$ROOT_DIR/firmware"
cargo build --release

BIN="$ROOT_DIR/firmware/target/xtensa-esp32s3-none-elf/release/omni-os"
PT="$ROOT_DIR/partitions/omni_32mb.csv"
BL="$ROOT_DIR/bootloader/omni_bootloader_esp32s3.bin"

echo "Flashing Omni OS (custom rollback bootloader + 32 MB 6-slot layout) to ${PORT}..."
espflash flash \
    --port "$PORT" \
    --flash-size 32mb \
    --bootloader "$BL" \
    --partition-table "$PT" \
    "$BIN"

# Ensure otadata (0xF000, 8 KB) is erased so bootloader always boots factory (Omni OS)
EMPTY_OTA="$(mktemp)"
python3 -c "open('$EMPTY_OTA','wb').write(b'\xff'*8192)"
espflash write-bin --port "$PORT" 0xF000 "$EMPTY_OTA"
rm -f "$EMPTY_OTA"

echo "Omni OS flashed cleanly!"
