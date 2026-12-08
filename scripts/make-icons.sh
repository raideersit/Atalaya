#!/usr/bin/env bash
# Genera todos los iconos de Atalaya a partir de la imagen original (packaging/icon/):
# PNG de 16 a 512 px para Linux y el .ico para Windows. Quita el fondo blanco (solo el que toca
# las esquinas, sin tocar los blancos de dentro) y centra la torre en un lienzo cuadrado.
# Requiere ImageMagick 7 (`magick`). Los resultados se guardan en el repositorio, así que la CI no
# necesita ImageMagick.
set -euo pipefail

cd "$(dirname "$0")/.."
SRC=packaging/icon/atalaya-original.webp
OUT=packaging/linux/icons
TMP="$(mktemp -d)"
trap 'rm -rf "${TMP:?}"' EXIT

W=$(magick identify -format '%w' "$SRC")
H=$(magick identify -format '%h' "$SRC")
magick "$SRC" -alpha set -fuzz 6% -fill none \
  -draw "color 0,0 floodfill" -draw "color $((W-1)),0 floodfill" \
  -draw "color 0,$((H-1)) floodfill" -draw "color $((W-1)),$((H-1)) floodfill" \
  -trim +repage -background none -gravity center -extent '%[fx:max(w,h)]x%[fx:max(w,h)]' \
  -bordercolor none -border 40 "$TMP/master.png"

mkdir -p "$OUT"
for s in 16 24 32 48 64 128 256 512; do
  magick "$TMP/master.png" -resize "${s}x${s}" "$OUT/atalaya-$s.png"
done
magick "$OUT/atalaya-256.png" "$OUT/atalaya-64.png" "$OUT/atalaya-48.png" "$OUT/atalaya-32.png" "$OUT/atalaya-16.png" packaging/windows/atalaya.ico
ls -lh "$OUT" packaging/windows/atalaya.ico
