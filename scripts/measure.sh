#!/usr/bin/env bash
# Mide el consumo de PerfDash (o de cualquier binario) frente al presupuesto.
# Uso: scripts/measure.sh [ruta-al-binario] [segundos=300]
# Ejemplo rápido (30 s): scripts/measure.sh target/release/perfdash 30
set -euo pipefail

cd "$(dirname "$0")/.."
BIN="${1:-target/release/perfdash}"
DURATION="${2:-300}"

[ -x "$BIN" ] || { echo "No existe $BIN. Compila antes con: cargo build --release" >&2; exit 2; }
cargo build --release -p perfdash-bench >/dev/null

"$BIN" &
PID=$!
trap 'kill "$PID" 2>/dev/null || true' EXIT

# Deja que la app termine de arrancar antes de medir (el arranque no es "reposo").
sleep 5
target/release/perfdash-bench --pid "$PID" --duration "$DURATION"
