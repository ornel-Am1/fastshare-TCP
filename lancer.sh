#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release -p transfert-daemon 2>&1 | tail -3

gnome-terminal -- bash -c "./target/release/transfert-daemon run --pseudo alice --port 8443; exec bash" &
sleep 1
gnome-terminal -- bash -c "./target/release/transfert-daemon run --pseudo bob --port 8444; exec bash" &
