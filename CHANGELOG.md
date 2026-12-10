# Changelog

Formato: [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/). Versión 0.1.0 aún sin publicar.

## [0.1.0] — sin publicar
### Añadido
- **Licencia GPL-3.0** (`LICENSE`); el RPM la declara en lugar de `Proprietary`.
- **Métricas base** (CPU total y por núcleo, RAM e intercambio, disco, red) con un único hilo recolector, muestreo adaptativo y búferes circulares (Fase 2).
- **GPU y temperaturas**: NVIDIA por NVML, AMD e Intel por sysfs/D3DKMT; hwmon en Linux y LibreHardwareMonitor en Windows (Fase 3).
- **Ping** (latencia, jitter, pérdida) y **FPS** propios; módulo opcional de FPS de juegos con MangoHud (Linux) y PresentMon (Windows), apagado por defecto (Fase 4).
- **Interfaz Slint**: tema claro/oscuro, widgets activables, modo compacto y pausa automática al ocultarse (Fase 5).
- **Vista de anillos** (por defecto), barras de espacio por disco, red con nombre de interfaz e IP, y opción de ocultar las IP.
- **Paquetes**: RPM, AppImage e instalador de Windows sin administrador, con CI «Paquetes» (Fase 7).
- **Scripts de medición**: `measure` y `profile` para Linux y Windows.

### Cambiado
- Optimización: temperaturas de ~0,20 % a ~0,04 % de un núcleo y gráficos 7 veces más baratos de preparar (Fase 6).
- Etiquetas legibles para los sensores de LibreHardwareMonitor («Disco 1», «Placa»).

### Corregido
- **Seguridad (Fase 8):** PresentMon ya no se lanza con Atalaya elevada; la CI usa herramientas con versión fija y huella verificada; `serde_json` actualizado (RUSTSEC-2026-0649 y -0650).
- Pánico con nombres de archivo de varios bytes en la carpeta de MangoHud.
- Windows: la detección de ventana oculta iba un evento atrasada (no volvía a Visible al restaurar).
- Texto inferior de las tarjetas de anillos pegado al gráfico.

### Conocido
- LibreHardwareMonitor **0.9.6** no expone WMI: usar la 0.9.3 para ver temperaturas en Windows.
- Binarios sin firmar (SmartScreen avisa en Windows; el RPM no lleva firma GPG).
- Sin probar: PresentMon con un juego y GPU Intel en Windows.
