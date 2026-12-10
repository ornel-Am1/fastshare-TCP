#!/usr/bin/env bash
# Lance FastShare avec priorité maximale (nécessite root)
# Usage : sudo ./lancer-prioritaire.sh [--release|--debug]

set -e

BIN_DIR="$(dirname "$0")/src-tauri/target/release"
BIN="$BIN_DIR/fastshare-app"

if [ "$1" = "--debug" ]; then
    BIN_DIR="$(dirname "$0")/src-tauri/target/debug"
    BIN="$BIN_DIR/fastshare-app"
fi

if [ ! -f "$BIN" ]; then
    echo "❌ Binaire introuvable : $BIN"
    echo "   Compile d'abord : cargo build --release --manifest-path src-tauri/Cargo.toml"
    exit 1
fi

if [ "$EUID" -ne 0 ]; then
    echo "⚠️  Lance avec sudo pour priorité maximale"
    echo "   sudo $0 $@"
    exit 1
fi

# Priorité CPU
renice -n -20 -p $$ > /dev/null

# Priorité I/O
ionice -c 1 -n 0 -p $$ > /dev/null

# Gouverneur performance
for cpu in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do
    echo performance > "$cpu" 2>/dev/null || true
done

echo "⚡ Lancement de FastShare avec priorité maximale"
exec "$BIN" "$@"
