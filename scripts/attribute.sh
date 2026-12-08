#!/usr/bin/env bash
# Atribución de consumo: mide Atalaya con cada widget solo (los demás apagados), por defecto y en
# modo compacto, y reparte el gasto por hilo. Sirve para ver qué pieza cuesta qué.
#
# Uso: scripts/attribute.sh [binario=target/release/atalaya] [segundos=60]
# Usa --config con archivos temporales: no toca las preferencias del usuario.
# Deja el equipo en reposo mientras corre (unos 70 s por configuración).
set -euo pipefail

cd "$(dirname "$0")/.."
BIN="${1:-target/release/atalaya}"
SECS="${2:-60}"
[ -x "$BIN" ] || { echo "No existe $BIN. Compila antes con: cargo build --release" >&2; exit 2; }

TMP="$(mktemp -d)"
trap 'rm -rf "${TMP:?}"' EXIT
WIDGETS="cpu memory gpu thermal disk network ping fps game_fps self_diag"

# cfg ETIQUETA "widgets encendidos" compacto → ruta del archivo
cfg() {
  local f="$TMP/$1.toml"
  { echo "compact = $3"; echo "[widgets]"
    for w in $WIDGETS; do
      case " $2 " in *" $w "*) echo "$w = true";; *) echo "$w = false";; esac
    done; } > "$f"
  echo "$f"
}

run() {
  echo "== $1"
  "$BIN" --config "$2" 2>/dev/null &
  local pid=$!
  sleep 6
  python3 scripts/profile-threads.py "$pid" "$SECS"
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
}

run "ningún widget (solo la ventana)" "$(cfg none '' false)"
for w in cpu memory gpu thermal disk network ping fps self_diag; do
  run "solo $w" "$(cfg "$w" "$w" false)"
done
run "por defecto (8 widgets)" "$(cfg def 'cpu memory gpu thermal disk network ping fps' false)"
run "compacto" "$(cfg comp 'cpu memory gpu thermal ping' true)"
