# Guía de instalación

Descarga el paquete de tu sistema desde [Releases](https://github.com/raideersit/Atalaya/releases) y verifica su huella con `SHA256SUMS`.

## Windows 10
1. Descarga `Atalaya-0.1.0-setup.exe` (Actions → **Paquetes** → artefacto `atalaya-windows-instalador`).
2. Ejecútalo. **No pide administrador**: instala solo para tu usuario en `%LOCALAPPDATA%\Programs\Atalaya`, con acceso directo en el menú Inicio.
3. El instalador **no está firmado**: SmartScreen puede avisar de «editor desconocido». Elige *Más información → Ejecutar de todas formas*.
4. Se desinstala desde *Configuración → Aplicaciones*. Tus preferencias (`%APPDATA%\atalaya\config.toml`) se conservan.

### Complementos opcionales de Windows
- **Temperaturas de CPU, disco y placa:** abre **LibreHardwareMonitor como administrador** y déjalo corriendo. Usa la **versión 0.9.3** (`LibreHardwareMonitor-net472.zip`): la 0.9.6 ya no expone WMI y Atalaya mostrará N/D. Sin LHM, las temperaturas salen N/D y todo lo demás funciona. Atalaya en sí no pide administrador.
- **FPS de juegos:** copia **PresentMon 2.x** junto a `atalaya.exe`, añade tu usuario al grupo **«Performance Log Users»** y activa «FPS de juego» en *Widgets*. Atalaya **no usará PresentMon si se ejecuta como administrador** (riesgo de elevación de privilegios). PresentMon gasta CPU propia, fuera del presupuesto de Atalaya.

## Fedora Linux
### RPM
```
sudo dnf install ./atalaya-0.1.0-1.x86_64.rpm
```
Aparece en el menú, categoría Sistema. Se quita con `sudo dnf remove atalaya`; las preferencias (`~/.config/atalaya/config.toml`) se conservan.

### AppImage
```
chmod +x Atalaya-0.1.0-x86_64.AppImage
./Atalaya-0.1.0-x86_64.AppImage
```
La de la CI funciona con glibc 2.35 o más nueva (por ejemplo Ubuntu 22.04). Sin FUSE: `APPIMAGE_EXTRACT_AND_RUN=1 ./Atalaya-….AppImage`.

### Complementos opcionales de Linux
- **FPS de juegos:** lanza el juego con MangoHud y esta configuración (el comando exacto lo imprime `cargo run -p atalaya-sensors --example probe`):
  ```
  MANGOHUD_CONFIG="autostart_log=1,log_interval=500,output_folder=$XDG_RUNTIME_DIR/atalaya-mangohud" mangohud <juego>
  ```
  En Steam: `MANGOHUD_CONFIG="…" mangohud %command%`. No hay API universal de FPS: el juego debe lanzarse con MangoHud, y esta inyección puede no gustarle a un anticheat.
- **Temperaturas:** se leen de hwmon/sysfs sin root. Algunos sensores (ventiladores por ACPI, SMART del NVMe) pueden no estar disponibles según el equipo.

## Si algo no aparece
Un widget en **N/D** significa que el sistema no expone ese dato. Ver `docs/PRUEBAS-MANUALES.md` para lo verificado en cada sistema.
