<p align="center">
  <img src="packaging/linux/icons/atalaya-256.png" width="128" alt="Icono de Atalaya: una torre de vigilancia con un pulso">
</p>

<h1 align="center">Atalaya</h1>

Monitor de rendimiento de escritorio para **Windows 10** y **Fedora Linux** que muestra en un solo panel CPU, memoria, GPU, temperaturas, disco, red, ping y FPS, consumiendo casi nada: **menos de 1 % de un núcleo y ~11–30 MB de RAM**, sin escribir a disco.

![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white) ![Slint](https://img.shields.io/badge/Slint-2379F4) ![Licencia](https://img.shields.io/badge/licencia-GPL--3.0-blue)

## Qué muestra
- **CPU:** uso total y por núcleo, frecuencia y temperatura.
- **Memoria:** RAM y intercambio, con disponible.
- **GPU:** uso, VRAM y temperatura (NVIDIA por NVML, AMD e Intel por sysfs en Linux y D3DKMT en Windows).
- **Temperaturas y ventiladores:** los que exponga el sistema (hwmon en Linux; LibreHardwareMonitor en Windows).
- **Discos y red:** espacio usado por disco, lectura/escritura, subida/bajada, nombre de la interfaz e IP.
- **Ping:** latencia, jitter y pérdida hacia `1.1.1.1` y `8.8.8.8` (configurable).
- **FPS:** los de la propia app y, opcionalmente, los de un juego (MangoHud en Linux, PresentMon en Windows).

Si un sensor no existe, se muestra **N/D**: Atalaya nunca inventa valores.

## Por qué consume tan poco
Un solo hilo recolector con muestreo adaptativo (1 s con el panel visible, 5 s en compacto, pausa si está oculto o minimizado), lectura directa de `/proc`, sysfs y APIs nativas (sin lanzar procesos por muestra), historial en búferes circulares en memoria e interfaz Slint con renderizador por software. Detalle y cifras en [`docs/CONSUMO.md`](docs/CONSUMO.md).

## Instalación
Las versiones están en la página de [**Releases**](https://github.com/raideersit/Atalaya/releases): instalador de Windows, RPM de Fedora y AppImage, con sus sumas de verificación.

Guía por sistema en [`docs/INSTALACION.md`](docs/INSTALACION.md): instalador `.exe` (Windows, sin administrador), RPM y AppImage (Fedora).

## Compilar
Requiere Rust 1.95 o más nuevo.
```
cargo build --release
cargo test --workspace
```
El ejecutable queda en `target/release/atalaya`. Paquetes: `scripts/package-linux.sh` en Linux; el instalador de Windows lo genera la CI «Paquetes».

## Documentación
- [`docs/ARQUITECTURA.md`](docs/ARQUITECTURA.md): decisiones, stack y presupuesto.
- `docs/FASE1.md` … `docs/FASE8.md`: informe de cada fase.
- [`docs/INTERFAZ-ANILLOS.md`](docs/INTERFAZ-ANILLOS.md): la vista de anillos.
- [`docs/PRUEBAS-MANUALES.md`](docs/PRUEBAS-MANUALES.md): lista de comprobación y resultados.
- [`CHANGELOG.md`](CHANGELOG.md).

## Licencia
Atalaya se distribuye bajo la [GNU General Public License v3.0](LICENSE) (`GPL-3.0-only`). Es compatible con la licencia GPL de Slint, la biblioteca de interfaz que usa.
