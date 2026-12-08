# Fase 7 — Empaquetado y pruebas en ambos sistemas

**Estado: RPM y AppImage generados y probados en Fedora; instalador de Windows escrito pero sin compilar ni probar; el flujo de la CI que genera los tres, sin ejecutar todavía.**

## Qué hay
- **`scripts/package-linux.sh [rpm|appimage|all]`**: compila en release y genera en `dist/` el RPM y/o la AppImage.
- **RPM** (`cargo-generate-rpm`, configurado en `crates/app/Cargo.toml`): instala `/usr/bin/atalaya`, el `.desktop` y el icono en 8 tamaños (16 a 512 px) de `hicolor`. Las dependencias las calcula la herramienta leyendo el binario (fontconfig, freetype, harfbuzz, glib2, glibc ≥ 2.39…) y se añaden a mano `libxkbcommon` y `libwayland-client`, que Slint carga en ejecución.
- **AppImage** (`appimagetool`): un solo archivo con el binario, el icono y el `.desktop`.
- **Instalador de Windows** (`packaging/windows/atalaya.nsi`, NSIS): instala **solo para el usuario actual** en `%LOCALAPPDATA%\Programs\Atalaya`, **sin administrador**, con acceso directo en el menú Inicio, entrada en *Aplicaciones* y desinstalador. No borra las preferencias.
- **Icono** (una torre de vigilancia con un pulso, elegido por el usuario; imagen original en `packaging/icon/`, tamaños PNG y `.ico` generados con `scripts/make-icons.sh`, que quita el fondo blanco) y **`atalaya.desktop`** (válido según `desktop-file-validate`).
- **CI `Paquetes`** (`.github/workflows/release.yml`): genera cada paquete en su entorno. Se lanza a mano, al cambiar el empaquetado en un PR y con etiquetas `v*`; los paquetes quedan como artefactos.
- **`docs/PRUEBAS-MANUALES.md`**: lista de comprobación para Fedora y para el equipo con Windows 10.

## Decisiones
- **Cada paquete se compila donde debe funcionar.** Un binario exige la glibc del sistema que lo compila: el de este Fedora (glibc 2.44) no correría en una distro más vieja, y el RPM generado en Ubuntu pediría bibliotecas con nombres que Fedora no tiene. Por eso la CI hace el RPM en un contenedor Fedora y la AppImage en Ubuntu 22.04 (glibc 2.35).
- **La AppImage no incluye las bibliotecas del sistema** (fontconfig, freetype…): usa las del equipo, presentes en cualquier escritorio. Incluirlas la haría más pesada y portable, pero exige `linuxdeploy`; queda como mejora.
- **Instalación por usuario en Windows**, sin administrador, coherente con la regla de no exigirlo.
- **Licencia: `Proprietary` como marcador** en el RPM (todos los derechos reservados, que es lo que hay hoy). Hay que cambiarla al elegir la licencia (pendiente del usuario).

## Verificado en Fedora (Ryzen 3 4300U)
- `rpm -qpi` y `rpm -qpl`: nombre, versión, 3 archivos esperados. **Todas las dependencias del RPM están instaladas** en este equipo.
- La **AppImage arranca sin ningún error** (0 líneas de error) y consume **0,59 % de CPU y 10,8 MB** con 0 escrituras en 30 s: igual que el binario suelto.
- El RPM pesa 4,5 MB y la AppImage 6,0 MB.

## Herramientas descargadas (con permiso del usuario)
`cargo-generate-rpm 0.21.1` (con `cargo install`) y `appimagetool` (15 MB, desde `github.com/AppImage/appimagetool`, en `~/.local/share/atalaya-tools/`).

## Pendiente / sin verificar
1. **Instalar el RPM de verdad** (`sudo dnf install ./atalaya-0.1.0-1.x86_64.rpm`): necesita sudo; lo hace el usuario con la lista de `docs/PRUEBAS-MANUALES.md`.
2. **Ejecutar la CI `Paquetes`** y comprobar que genera los tres paquetes (nunca corrió).
3. **Probar el instalador de Windows** en el equipo con Windows 10: instalación sin administrador, acceso directo, desinstalación.
4. **El instalador y el binario no están firmados:** Windows SmartScreen mostrará un aviso de "editor desconocido". Firmar requiere un certificado de pago; queda como decisión futura.
5. El ejecutable de Windows **no lleva el icono embebido** (el acceso directo sí usa el `.ico`). Embeberlo requiere un recurso de Windows en la compilación.
6. **PresentMon no se incluye** en el instalador (módulo opcional de FPS de juegos): el usuario lo copia junto a `atalaya.exe`.
7. La **AppImage en otras distribuciones** no se probó (solo en Fedora).
