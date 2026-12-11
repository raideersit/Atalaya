#!/usr/bin/env bash
# Escribe en la salida estándar las notas de una versión: su sección del CHANGELOG y la tabla de
# descargas. Uso: scripts/release-notes.sh 0.1.0
set -euo pipefail

cd "$(dirname "$0")/.."
VERSION="${1:?uso: release-notes.sh VERSION (por ejemplo 0.1.0)}"

# Sección «## [VERSION] …» hasta la siguiente «## [».
SECTION="$(awk -v v="$VERSION" '
  $0 ~ "^## \\[" v "\\]" { on = 1; next }
  on && /^## \[/ { exit }
  on { print }
' CHANGELOG.md)"

if [ -z "$(printf '%s' "$SECTION" | tr -d '[:space:]')" ]; then
  echo "No hay sección [$VERSION] en CHANGELOG.md" >&2
  exit 1
fi

cat <<NOTAS
$SECTION

---

## Descargas

| Sistema | Archivo | Notas |
|---|---|---|
| Windows 10 / 11 | \`Atalaya-$VERSION-setup.exe\` | Se instala **sin administrador**. No está firmado: SmartScreen avisará de «editor desconocido» (*Más información → Ejecutar de todas formas*). |
| Fedora | \`atalaya-$VERSION-1.x86_64.rpm\` | \`sudo dnf install ./atalaya-$VERSION-1.x86_64.rpm\`. No lleva firma GPG. |
| Linux (otras) | \`Atalaya-$VERSION-x86_64.AppImage\` | \`chmod +x\` y ejecutar. Requiere glibc 2.35 o más nueva (Ubuntu 22.04 o posterior). |

\`SHA256SUMS\` contiene la huella de cada archivo. Verifica con \`sha256sum -c SHA256SUMS\` (Linux) o \`Get-FileHash\` (Windows).

Guías de instalación: [docs/INSTALACION.md](https://github.com/raideersit/Atalaya/blob/v$VERSION/docs/INSTALACION.md). Licencia: GPL-3.0.
NOTAS
