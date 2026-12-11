# Pruebas manuales de los paquetes

Marca cada casilla al probarla. Los paquetes salen de la CI (Actions → **Paquetes** → *Run workflow* → artefactos) o de `scripts/package-linux.sh` en Linux.

## Equipo con Linux (Fedora)

### RPM
- [ ] `sudo dnf install ./atalaya-0.1.0-1.x86_64.rpm` instala sin errores ni dependencias faltantes.
- [ ] Atalaya aparece en el menú de aplicaciones, categoría Sistema, **con su icono**.
- [ ] Se abre desde el menú y desde la terminal (`atalaya`).
- [ ] `rpm -V atalaya` no muestra diferencias.
- [ ] `sudo dnf remove atalaya` la quita y desaparece del menú.
- [ ] Las preferencias (`~/.config/atalaya/config.toml`) **siguen ahí** tras desinstalar.

### AppImage
- [ ] `chmod +x Atalaya-0.1.0-x86_64.AppImage && ./Atalaya-0.1.0-x86_64.AppImage` abre el panel.
- [ ] Funciona en otra distribución con glibc 2.35 o más nueva (por ejemplo Ubuntu 22.04). La compilada en Fedora **no** sirve para eso: usar la que genera la CI.
- [ ] Sin FUSE: `APPIMAGE_EXTRACT_AND_RUN=1 ./Atalaya-….AppImage` también abre.

### Interfaz de anillos (ambos)
- [ ] Por defecto se ven **anillos** (CPU, GPU, Memoria con Intercambio) y **barras** de espacio en Discos.
- [ ] *Widgets → Aspecto*: el interruptor de anillos alterna con la vista de gráficos y se conserva al reabrir.
- [ ] La tarjeta de **Red** muestra el nombre de la interfaz y las direcciones IPv4 e IPv6; el interruptor de IP las oculta y solo queda el nombre.
- [ ] El espacio de cada disco coincide con `df` (Linux) o con el Explorador de archivos (Windows).

### Comportamiento (ambos)
- [ ] Los widgets muestran datos, o "N/D" sin inventar valores, según el hardware.
- [ ] Tema: sistema, claro y oscuro; se conserva al reabrir.
- [ ] Modo compacto: se ve la línea completa y "Expandir" vuelve al panel.
- [ ] Al **minimizar** o tapar la ventana, el consumo baja (`scripts/profile-threads.py`) y al restaurar vuelve a actualizar.
- [ ] Consumo con el panel visible: menos de 2 % de un núcleo y menos de 80 MB (`scripts/measure.sh`).
- [ ] Sin escrituras a disco en uso normal (solo al cambiar una preferencia).

## Equipo con Windows 10

### Instalador (`Atalaya-0.1.0-setup.exe`)
- [x] Se ejecuta **sin pedir administrador** (no sale el aviso de UAC). *(2026-12-09, Windows 10 19045, instalación silenciosa `/S`)*
- [ ] Windows SmartScreen puede avisar de "editor desconocido": el instalador **no está firmado**. Anotar qué pasa al elegir *Más información → Ejecutar de todas formas*.
- [x] Instala en `%LOCALAPPDATA%\Programs\Atalaya` y crea el acceso directo en el menú Inicio.
- [ ] La casilla final "Abrir Atalaya" abre el panel.
- [x] Atalaya aparece en *Configuración → Aplicaciones* (clave en HKCU) y se desinstala sin dejar carpeta, menú ni registro. *(probado con `desinstalar.exe /S`)*
- [x] Tras desinstalar, `%APPDATA%\atalaya\config.toml` **sigue existiendo**. *(2026-12-11, instalador de la release v0.1.0, hash SHA-256 verificado contra `SHA256SUMS`; instalación y desinstalación silenciosas con un `config.toml` creado a mano. Falta el asistente gráfico y la casilla «Abrir Atalaya».)*

### Comportamiento
- [ ] Todo lo de la lista de Linux. `scripts\measure.ps1` (300 s, anillos): 0,37 % de un núcleo, 29 MB, 0 bytes escritos. Tema y modo compacto sin probar a mano.
- [x] **Discos y red nuevos:** salen C: y G:, y la red muestra Ethernet con IPv4 e IPv6. *(2026-12-09)*
- [x] **Detección de ventana oculta:** minimizar → Background y restaurar → Visible (probado con mensajes del sistema tras corregir un desfase de un evento). Falta probar tapar con otra ventana y con el ratón.
- [ ] GPU: NVIDIA (NVML) **probada** (GTX 1050: uso, temperatura y VRAM, sin duplicados). Intel (D3DKMT) sin probar: este equipo no la tiene.
- [x] Temperaturas: con LibreHardwareMonitor **0.9.3** abierto como administrador salen valores (CPU 65 °C, GPU 53 °C); sin él, "N/D". **Con LHM 0.9.6 salen N/D** (no crea el espacio WMI; ver `docs/FASE3.md`).
- [ ] Ping a `1.1.1.1` y `8.8.8.8` coincide con `ping.exe`. *(Funciona: 20 ms y 18 ms; falta compararlo con `ping.exe`.)*
- [ ] FPS de un juego con PresentMon (opcional): ver `docs/FASE4.md`. Argumentos verificados con PresentMon 2.6.1; falla con `access denied` sin el grupo «Performance Log Users»; captura con un juego sin probar.
- [x] Perfilado por hilo (`scripts\profile.ps1 -Exe …talaya.exe -Attribute`): por defecto 0,27 % de un núcleo, compacto 0,06 %; el widget más caro, 0,17 % (GPU y Disco). Temperaturas sin medir (sin LibreHardwareMonitor).
