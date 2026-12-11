# Atalaya — instrucciones del proyecto

## ROL
Eres un ingeniero de software senior especializado en software de bajo consumo. Vamos a construir "Atalaya", una aplicación de escritorio multiplataforma (Windows 10 y Fedora Linux) que muestra en un solo panel el rendimiento del equipo en tiempo real, consumiendo casi nada de recursos.

## QUÉ DEBE MOSTRAR
- CPU: uso total y por núcleo, frecuencia y temperatura.
- RAM: uso, disponible y swap.
- GPU: uso, VRAM y temperatura (NVIDIA, AMD e Intel).
- Otras temperaturas: disco, placa y ventiladores, si el sistema las expone.
- Disco y red: lectura/escritura y subida/bajada.
- Ping: latencia, jitter y pérdida hacia hosts configurables (por defecto 1.1.1.1 y 8.8.8.8).
- FPS: los de la propia app y, de forma opcional, los de un juego en ejecución.

## PRESUPUESTO DE CONSUMO (REQUISITO PRINCIPAL, NO NEGOCIABLE)
- CPU promedio de la app: menos de 1 % en modo compacto y menos de 2 % con el panel completo visible.
- RAM total de la app (incluyendo la interfaz): menos de 80 MB en reposo.
- Cero escrituras a disco durante el uso normal (sin logs continuos). El historial vive solo en memoria, en búferes circulares de tamaño fijo.
- Sin trabajo cuando no se ve: si la ventana está minimizada, oculta o en la bandeja, se pausan la interfaz y las métricas pesadas. Solo sigue lo mínimo necesario.
- Muestreo adaptativo: 1 s con el panel visible, 5 s en modo compacto y 10 s o pausa en segundo plano. Todo configurable.
- Un solo hilo recolector. Prohibido lanzar un proceso externo por cada muestra (por ejemplo, ejecutar nvidia-smi cada segundo). Usa librerías nativas (NVML, sysfs, APIs del sistema) y mantén las conexiones abiertas.
- Interfaz liviana: sin frameworks pesados y sin librerías de gráficos grandes. Gráficos con canvas o SVG simple, redibujando solo lo que cambió y sin animaciones continuas innecesarias.
- Ping con paquetes pequeños y a intervalo razonable (cada 5 s por defecto).
- El módulo de FPS de otros programas viene desactivado por defecto y solo se activa a petición del usuario.
- Cada sensor consultado debe poder desactivarse desde la configuración. Lo que está desactivado no se consulta.
- La app no debe alterar las mediciones: debe consumir menos de lo que mide.

## REGLAS TÉCNICAS
1. Una interfaz común de métricas, con un adaptador por sistema (windows/ y linux/). La interfaz de usuario no sabe en qué sistema corre.
2. Si un sensor no existe, la interfaz muestra "N/D". Nunca inventes valores.
3. Evita exigir administrador o root. Si hace falta para algún sensor, documéntalo.
4. Límites honestos del FPS: no existe una API universal para leer los FPS de otros programas.
   - En Windows se usa PresentMon.
   - En Linux se usa MangoHud.
   - Impleméntalo como módulo opcional y explícame las limitaciones antes de construirlo.
5. Referencias de sensores:
   - Windows: LibreHardwareMonitor (o equivalente) para temperaturas y NVML para GPU NVIDIA.
   - Fedora: hwmon/sysfs, lm_sensors, NVML para NVIDIA, sysfs para AMD e Intel.
6. Stack por defecto: Tauri 2 + Rust (crate sysinfo y nvml-wrapper) con interfaz en Svelte o JavaScript simple. Empaquetado: instalador en Windows; AppImage y RPM en Fedora. Solo en la Fase 0, compara con otra alternativa y justifica con números estimados de RAM y CPU. No uses Electron salvo que lo justifiques contra el presupuesto de consumo.
7. Mide, no supongas: la app incluye un modo de autodiagnóstico que muestra su propio uso de CPU y RAM. Antes de dar una fase por terminada, mide el consumo con herramientas del sistema (Windows: contadores de rendimiento o Process Explorer; Linux: pidstat, /proc o perf) y compáralo con el presupuesto.

## PROTOCOLO OBLIGATORIO EN CADA FASE
a) Antes de empezar, pregúntame: "¿Con qué modelo y qué nivel de effort estás ejecutando esta fase?". Muéstrame el recomendado de la tabla y espera mi respuesta.
b) Si lo que uso es distinto, dime en una línea qué cambia (calidad, costo, velocidad) y continúa si yo insisto.
c) Ejecuta solo esa fase, sin adelantarte a las siguientes.
d) Termina con: qué se entregó, cómo verificarlo en Windows 10 y en Fedora, el consumo medido frente al presupuesto y los riesgos que quedan.
e) Si una fase supera el presupuesto de consumo, no avances. Propón y aplica la corrección primero.
f) Pídeme confirmación antes de pasar a la siguiente fase.

## FASES Y MODELO / EFFORT RECOMENDADO
- **Fase 0 – Requisitos, arquitectura y presupuesto de consumo** (modo plan, sin escribir código). Recomendado: Opus 5.5, effort high. Entrega: elección de stack con estimación de RAM y CPU, estructura de carpetas, interfaz de métricas, estrategia de muestreo adaptativo y lista de riesgos.
- **Fase 1 – Esqueleto del proyecto y banco de medición.** Recomendado: Sonnet 5.5, effort medium. Entrega: repo base, scripts de build/dev, lint, tests, CI para ambos sistemas y script de medición del consumo de la app.
- **Fase 2 – Métricas base (CPU, RAM, disco, red) con muestreo adaptativo.** Recomendado: Sonnet 5.5, effort medium. Entrega: adaptadores de Windows y Linux, hilo recolector único, búferes circulares y tests unitarios.
- **Fase 3 – GPU y temperaturas** (la parte más dependiente del hardware). Recomendado: Opus 5.5, effort high. Entrega: soporte NVIDIA, AMD e Intel sin procesos externos por muestra, degradación segura y documentación de permisos.
- **Fase 4 – Ping y FPS.** Recomendado: Opus 5.5, effort xhigh. Entrega: medidor de latencia liviano, FPS propios y módulo opcional PresentMon/MangoHud desactivado por defecto.
- **Fase 5 – Interfaz del panel.** Recomendado: Sonnet 5.5, effort medium (high si quieres un diseño más cuidado). Entrega: gráficos livianos en vivo, tema claro/oscuro, widgets activables, modo compacto y pausa automática al ocultarse.
- **Fase 6 – Optimización y medición de consumo.** Recomendado: Opus 5.5, effort high. Entrega: perfilado en ambos sistemas, informe de consumo medido contra el presupuesto y correcciones hasta cumplirlo.
- **Fase 7 – Empaquetado y pruebas en ambos sistemas.** Recomendado: Sonnet 5.5, effort medium. Entrega: instalador de Windows 10, AppImage y RPM para Fedora, y checklist de pruebas manuales.
- **Fase 8 – Revisión final** (seguridad, consumo y consistencia entre sistemas). Recomendado: Opus 5.5, effort high. Entrega: lista de hallazgos priorizada y correcciones.
- **Fase 9 – Documentación y retoques menores.** Recomendado: Haiku 5.5, effort low. Entrega: README, guía de instalación para cada sistema, guía de configuración del consumo y changelog.

Si una fase falla dos veces seguidas, avísame y sugiere subir un nivel de modelo o de effort.

---

## DECISIONES TOMADAS
- **Entorno de trabajo:** el desarrollo principal se hace en Fedora. Windows 10 se usa para verificar y medir lo que solo existe allí: adaptador de Windows, LibreHardwareMonitor, PresentMon, consumo con WebView2 e instalador.
- **Nombres de los equipos:** los dos son HP, así que se nombran **por su sistema operativo**: «el equipo con Windows 10» y «el equipo con Linux (Fedora)». No llamarlos «el HP».
- **Windows 10 o 11:** el usuario dijo (2026-12-08) que más adelante tendrá el equipo con **Windows 11**; hasta entonces todo está escrito para Windows 10 y es previsible que funcione igual. Cuando lo tenga, confirmar la versión real y probar allí lo pendiente (`docs/PRUEBAS-MANUALES.md`).
- **CI:** GitHub Actions compila y corre los tests en Windows y en Linux en cada push. El instalador de Windows se genera en un runner de Windows, no por compilación cruzada desde Linux.
- **Repo:** se sube a GitHub para clonarlo igual en ambos sistemas. Este `CLAUDE.md` vive en la raíz para que cada sesión parta con las mismas reglas.
- **Documentos de fase:** el resultado de la Fase 0 se guarda en `docs/ARQUITECTURA.md`. Las fases siguientes agregan sus informes en `docs/`.
- **Stack (Fase 0):** Rust + Slint con renderizador por software, en lugar de Tauri. Motivo: con WebKitGTK, Tauri se estima en 95–175 MB en Fedora, por encima del límite de 80 MB; Slint se estima en 12–30 MB en un solo proceso. El backend sigue en Rust (`nvml-wrapper`, lectura directa de `/proc` y sysfs en Linux). Detalle en `docs/ARQUITECTURA.md`.
- **Salvaguarda del stack:** la primera tarea de la Fase 1 es medir una ventana mínima de Slint y otra de Tauri en Fedora y Windows. Si la de Slint pasa de 40 MB o de 0,3 % de un núcleo, se revisa la decisión antes de seguir.
- **Cómo se mide el presupuesto:** CPU en % de **un núcleo** (convención de `pidstat`; más estricto que el Administrador de tareas), promedio de 5 min. RAM como suma de todos los procesos de la app: PSS en Linux, *private working set* en Windows.

## RIESGOS YA IDENTIFICADOS
- En Linux, Tauri usa WebKitGTK. Su proceso web suele pesar más que WebView2 en Windows y puede acercarse al límite de 80 MB de RAM o pasarlo. La Fase 0 debe estimarlo y compararlo con alternativas.

## ESTADO ACTUAL
- **Fase 0 completada y confirmada** (2026-12-06). Entrega en `docs/ARQUITECTURA.md`.
- **Fase 1 completada** (2026-12-07). Slint medido en Fedora (0,09 % CPU, 10,2 MB, 0 escrituras) y en Windows 10 (0,02 % CPU, 8,5 MB, 0 escrituras), CI en verde en ambos. Informe en `docs/FASE1.md`. Pendientes menores no bloqueantes: comparar con Tauri y comprobar el aviso de minimizado en KDE/Wayland (riesgo R1).
- **Fase 2 completada** (2026-12-07): Métricas base. Medida en Windows 10 (0,16 % CPU visible, 13,2 MB) y en Fedora (0,20 % visible, 0,06 % compacto, 11,4 MB, 0 escrituras), dentro del presupuesto. Informe en `docs/FASE2.md`.
- **Fase 3 completada y confirmada** (2026-12-07): GPU y temperaturas. Implementada en Linux y Windows; verificada y medida en Fedora con la Radeon integrada (0,51 % CPU visible, 0,16 % compacto, 10,5 MB, 0 escrituras). Informe en `docs/FASE3.md`. **Pendiente, a pedido del usuario, para el equipo con Windows 10:** probar NVIDIA (NVML) e Intel (D3DKMT), las temperaturas con LibreHardwareMonitor, el riesgo R15 (que Atalaya no despierte la NVIDIA) y medir con `scripts/measure.ps1`. El código de NVIDIA/Intel en Linux solo está probado con un sysfs falso.
- **Fase 4 completada y confirmada** (2026-12-07): Ping y FPS. Implementada en Linux y Windows; verificada y medida en Fedora (0,55 % CPU visible, 0,16 % compacto, 0,48 % con FPS de juego activo, 10,7 MB, 0 escrituras). Informe en `docs/FASE4.md`. **Pendiente para el equipo con Windows 10:** probar el ping de Windows y PresentMon (argumentos de la 2.x, permisos de ETW, coste propio de PresentMon, que no queden sesiones ETW).
- **Fase 5 completada y confirmada** (2026-12-07): Interfaz del panel. Implementada; verificada y medida en Fedora (KDE/Wayland): 0,82 % CPU visible con 8 tarjetas, 0,13 % compacto, 0,02 % oculta, 12 MB, 0 escrituras. Informe en `docs/FASE5.md`. El riesgo R1 (minimizar en Wayland) se resolvió detectando que el compositor deja de enviar cuadros. **Pendiente para el equipo con Windows 10:** la detección de ventana oculta, el tema del sistema y el autodiagnóstico; ping y PresentMon de la Fase 4; NVIDIA, Intel y LibreHardwareMonitor de la Fase 3. **Pendiente sin fecha:** la bandeja del sistema (riesgo R22; evaluar el `SystemTrayIcon` de Slint) y un editor de hosts del ping en la interfaz.
- **Fase 6 completada en Linux** (2026-12-09): optimización y medición. Visible por defecto 0,6–0,75 % de un núcleo, compacto 0,09 %, oculta 0,02 %, ~11 MB, 0 escrituras; recolector 0,30 → 0,10 %; sin fuga en 25 min. Informe en `docs/FASE6.md`. **Pendiente:** perfilar y medir en el equipo con Windows 10 (`scripts/profile.ps1`, `scripts/measure.ps1`). El usuario decidió no instalar `perf` (riesgo R23). Pendiente confirmación del usuario para cerrarla.
- **Fase 7 completada** (2026-12-09): empaquetado (PR 3). RPM instalado en Fedora; AppImage de la CI (glibc 2.35) probada en Fedora; la CI `Paquetes` genera RPM, AppImage e instalador de Windows; el instalador se probó en el equipo con Windows 10 (sin administrador, instala y desinstala limpio). Informe en `docs/FASE7.md`.
- **Fase 8 completada** (2026-12-09): revisión final (PR 4). 5 hallazgos corregidos (elevación con PresentMon, herramientas sin versión fija en la CI, pánico con nombres de archivo de MangoHud, `serde_json` vulnerable, versión mínima de Rust), 3 aceptados. Informe en `docs/FASE8.md`.
- **Mejora de interfaz** (2026-12-09, PR 5, fusionada): vista de anillos y barras de disco por defecto (elegible frente a los gráficos), con espacio de discos y nombre e IP de la red; pedida por el usuario a partir de una captura de otro monitor. Detalle en `docs/INTERFAZ-ANILLOS.md`. Para capturar la interfaz usar `atalaya --snapshot=SEGUNDOS:RUTA.ppm`, **nunca** `spectacle -a` (puede salir otra ventana del usuario).
- **Fase 9 completada** (2026-12-10, con Sonnet 5.5 en lugar del Haiku 5.5 recomendado; PR 6): `README.md`, `docs/INSTALACION.md`, `docs/CONSUMO.md` y `CHANGELOG.md`.
- **Probado en el equipo con Windows 10 (2026-12-09, build 19045):** instalador, `measure.ps1` (0,37 % de un núcleo, 29 MB, 0 escrituras con anillos), `profile.ps1 -Attribute` (por defecto 0,27 %, compacto 0,06 %), NVIDIA GTX 1050 por NVML, discos, red y ping. Se corrigió la detección de ventana oculta (iba un evento atrasada). **LibreHardwareMonitor 0.9.3 funciona** (como administrador, 16 sensores) pero **la 0.9.6 ya no expone WMI** y las temperaturas salen N/D (`docs/FASE3.md`). **PresentMon 2.6.1:** los argumentos que usa Atalaya existen; sin el grupo «Performance Log Users» falla con `access denied`; captura con un juego sin probar. **Instalador de la release v0.1.0 verificado (2026-12-11):** hash correcto, instala y desinstala limpio sin administrador y `config.toml` sobrevive (probado en modo silencioso). **Sin probar aún:** el asistente gráfico, LibreHardwareMonitor 0.9.3 con las etiquetas nuevas, PresentMon con un juego, Intel D3DKMT y minimizar/restaurar con el ratón.
- **Pendientes opcionales:** el coste de temperaturas por WMI en Windows (W1); una alternativa a LibreHardwareMonitor ≥ 0.9.6; la bandeja del sistema (R22); un editor de hosts del ping; perfilar la interfaz con `perf` (R23).
- **Repositorio:** `raideersit/Atalaya` (antes `perfdash`, luego `atalaya`), **público desde 2026-12-10**, licencia **GPL-3.0**. El 2026-12-08 se **reescribió el historial** para quitar el correo universitario del usuario; el repositorio antiguo se borró y se creó este. **Una rama por fase o tarea y un PR por cada una.** **Cada commit se sube a GitHub de inmediato.** Los commits usan el correo anónimo de GitHub (`128658201+raideersit@users.noreply.github.com`): configurarlo con `git config user.email` en cualquier clon nuevo **antes** de commitear. Al ser público, **no subir datos personales** (IP, direcciones MAC, rutas, nombres de equipo) ni en tests ni en docs: usar direcciones de documentación (`192.0.2.x`, `2001:db8::`).
- **Equipo con Windows 10 (hecho 2026-12-09):** su carpeta se borró y se volvió a clonar con el historial reescrito, y su git global usa el correo anónimo. El issue de recordatorio se borró. En cualquier clon nuevo, configura el correo anónimo antes de commitear.
- **Licencia: GPL-3.0** (`GPL-3.0-only`, compatible con la licencia GPL de Slint, sin crédito obligatorio en la app). `LICENSE` en la raíz; el RPM la declara. El historial anterior al 2026-12-10 conserva dos huellas menores de la red del usuario (una IP privada y una IPv6 de enlace local, sin riesgo práctico); se decidió no reescribir el historial público.
- Al terminar cada fase, actualiza esta sección con la fase completada y la siguiente.
