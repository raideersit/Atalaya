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
- [ ] Se ejecuta **sin pedir administrador** (no sale el aviso de UAC).
- [ ] Windows SmartScreen puede avisar de "editor desconocido": el instalador **no está firmado**. Anotar qué pasa al elegir *Más información → Ejecutar de todas formas*.
- [ ] Instala en `%LOCALAPPDATA%\Programs\Atalaya` y crea el acceso directo en el menú Inicio.
- [ ] La casilla final "Abrir Atalaya" abre el panel.
- [ ] Atalaya aparece en *Configuración → Aplicaciones* y se desinstala desde ahí.
- [ ] Tras desinstalar, `%APPDATA%\atalaya\config.toml` **sigue existiendo**.

### Comportamiento
- [ ] Todo lo de la lista de Linux (widgets, tema, compacto, minimizar, consumo con `scripts\measure.ps1`).
- [ ] **Discos y red nuevos (sin probar):** solo salen las unidades fijas (C:, D:…), y la red muestra el nombre del adaptador y sus IP.
- [ ] **Detección de ventana oculta:** minimizar y tapar con otra ventana; con `ATALAYA_DEBUG_EVENTS=1` deben verse los cambios de modo.
- [ ] GPU: NVIDIA (NVML) e Intel (D3DKMT) aparecen sin duplicados.
- [ ] Temperaturas: con LibreHardwareMonitor abierto como administrador salen valores; sin él, "N/D" sin errores.
- [ ] Ping a `1.1.1.1` y `8.8.8.8` coincide con `ping.exe`.
- [ ] FPS de un juego con PresentMon (opcional): ver `docs/FASE4.md`.
- [ ] Perfilado por hilo: `scripts\profile.ps1 -Exe …\atalaya.exe`.
