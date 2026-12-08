#!/usr/bin/env bash
# Genera los paquetes de Linux en dist/: un RPM (Fedora) y/o una AppImage.
# Uso: scripts/package-linux.sh [rpm|appimage|all]   (por defecto: all)
# Un RPM debe generarse en Fedora y una AppImage en la distro más antigua que se quiera soportar
# (el binario exige la glibc del equipo donde se compila); por eso la CI usa dos entornos.
# Requiere: cargo-generate-rpm (`cargo install cargo-generate-rpm`) y appimagetool
# (variable APPIMAGETOOL; por defecto ~/.local/share/atalaya-tools/appimagetool-x86_64.AppImage).
set -euo pipefail

cd "$(dirname "$0")/.."
APPIMAGETOOL="${APPIMAGETOOL:-$HOME/.local/share/atalaya-tools/appimagetool-x86_64.AppImage}"
WHAT="${1:-all}"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"

cargo build --release -p atalaya
mkdir -p dist

if [ "$WHAT" = rpm ] || [ "$WHAT" = all ]; then
  rm -f dist/atalaya-*.rpm
  cargo generate-rpm -p crates/app -o dist/
fi

if [ "$WHAT" = appimage ] || [ "$WHAT" = all ]; then

# AppImage: un directorio con la app, su icono y su .desktop, empaquetado en un solo archivo.
rm -rf dist/AppDir
mkdir -p dist/AppDir/usr/bin
cp target/release/atalaya dist/AppDir/usr/bin/atalaya
cp packaging/linux/atalaya.desktop dist/AppDir/atalaya.desktop
cp packaging/linux/icons/atalaya-256.png dist/AppDir/atalaya.png
cp packaging/linux/icons/atalaya-256.png dist/AppDir/.DirIcon
ln -s usr/bin/atalaya dist/AppDir/AppRun
rm -f dist/Atalaya-*.AppImage
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" dist/AppDir "dist/Atalaya-$VERSION-x86_64.AppImage"
rm -rf dist/AppDir
fi

echo
ls -lh dist/
