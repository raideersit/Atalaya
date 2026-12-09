//! FPS de un juego en Windows con PresentMon (Intel, MIT). Módulo opcional, desactivado por
//! defecto: apagado no lanza ni lee nada.
//!
//! No hay una API universal para los FPS de otro programa. PresentMon los obtiene de los eventos
//! ETW del sistema gráfico, sin inyectarse en el juego. Atalaya lanza **un** proceso PresentMon
//! mientras el módulo está activo (no uno por muestra) y lee su CSV por un pipe de 1 MB, sin
//! bloquear, desde el hilo recolector. Se muestra el proceso en primer plano o, si este no
//! presenta cuadros, el que más presentó.
//!
//! Requisitos y límites:
//! - `PresentMon*.exe` (versión 2.x) junto a `atalaya.exe`; no se incluye todavía (Fase 7).
//! - ETW exige pertenecer al grupo "Performance Log Users" (o administrador).
//! - **Seguridad:** si Atalaya corre como administrador, el módulo NO lanza PresentMon. El
//!   ejecutable se busca en la carpeta de Atalaya, que el instalador pone en `%LOCALAPPDATA%` y
//!   puede modificar cualquier programa del usuario: lanzarlo elevado permitiría a un programa
//!   sin privilegios conseguirlos dejando ahí un `PresentMon*.exe` falso. Usar el grupo.
//! - PresentMon gasta su propia CPU: ese coste se mide aparte del presupuesto de Atalaya.
//!
//! SIN PROBAR EN HARDWARE TODAVÍA: se verifica en el equipo con Windows 10.

use std::fs::File;
use std::io::Read;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use atalaya_core::{Snapshot, Source, SourceId};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::Pipes::{CreatePipe, PeekNamedPipe};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::fps_parse::PresentMonCsv;

const SESSION: &str = "AtalayaFPS";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Búfer del pipe: a 1 muestra/s cabe holgado el CSV de un juego a cientos de FPS.
const PIPE_BYTES: u32 = 1 << 20;
/// Tras un fallo (sin permisos, ejecutable incompatible) no se reintenta antes de esto.
const RETRY: Duration = Duration::from_secs(30);

/// `PresentMon*.exe` en la carpeta de Atalaya.
fn find_exe() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_owned();
    std::fs::read_dir(dir).ok()?.find_map(|e| {
        let e = e.ok()?;
        let n = e.file_name().to_string_lossy().to_ascii_lowercase();
        (n.starts_with("presentmon") && n.ends_with(".exe")).then(|| e.path())
    })
}

pub fn setup_hint() -> String {
    "Copia PresentMon 2.x (PresentMon*.exe) en la carpeta de atalaya.exe y agrega tu usuario al grupo \
     \"Performance Log Users\" (requiere cerrar sesión). Por seguridad no funciona si Atalaya se \
     ejecuta como administrador."
        .to_owned()
}

/// ¿Corre este proceso elevado (administrador)? Si no se puede saber, se asume que sí: es el caso
/// en el que no hay que lanzar nada desde una carpeta que el usuario puede modificar.
fn is_elevated() -> bool {
    // SAFETY: token del proceso actual, solo lectura; se cierra antes de salir.
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return true;
        }
        let mut e: TOKEN_ELEVATION = std::mem::zeroed();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut e as *mut _ as *mut core::ffi::c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        ) != 0;
        CloseHandle(token);
        !ok || e.TokenIsElevated != 0
    }
}

fn foreground_pid() -> Option<u32> {
    // SAFETY: llamadas sin estado; el HWND solo se usa para consultar su proceso.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        (pid != 0).then_some(pid)
    }
}

#[derive(Default)]
pub struct PresentMon {
    exe: Option<PathBuf>,
    child: Option<Child>,
    pipe: Option<File>,
    csv: PresentMonCsv,
    buf: Vec<u8>,
    failed_at: Option<Instant>,
}

impl PresentMon {
    fn start(&mut self) -> bool {
        let Some(exe) = &self.exe else {
            return false;
        };
        let (mut r, mut w) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: crea un pipe anónimo no heredable; std duplica como heredable solo el extremo
        // de escritura que recibe el hijo.
        if unsafe { CreatePipe(&mut r, &mut w, std::ptr::null(), PIPE_BYTES) } == 0 {
            return false;
        }
        // SAFETY: handles recién creados y válidos; pasan a ser propiedad de OwnedHandle.
        let (r, w) = unsafe {
            (
                OwnedHandle::from_raw_handle(r),
                OwnedHandle::from_raw_handle(w),
            )
        };
        let child = Command::new(exe)
            .args([
                "--output_stdout",
                "--no_console_stats",
                "--v1_metrics",
                "--session_name",
                SESSION,
                "--stop_existing_session",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::from(w))
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        match child {
            Ok(c) => {
                self.child = Some(c);
                self.pipe = Some(File::from(r));
                self.csv = PresentMonCsv::default();
                true
            }
            Err(_) => false,
        }
    }

    fn stop(&mut self) {
        self.pipe = None;
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
            // La sesión ETW sobrevive al proceso: se pide a PresentMon que la cierre (un
            // proceso breve, una sola vez, sin esperarlo).
            if let Some(exe) = &self.exe {
                let _ = Command::new(exe)
                    .args(["--terminate_existing_session", "--session_name", SESSION])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
            }
        }
    }

    /// Lee todo lo que haya en el pipe sin bloquear.
    fn drain(&mut self) {
        let Some(pipe) = &mut self.pipe else {
            return;
        };
        if self.buf.is_empty() {
            self.buf = vec![0; 64 * 1024];
        }
        for _ in 0..32 {
            let mut avail = 0u32;
            // SAFETY: consulta cuántos bytes hay sin leerlos.
            let ok = unsafe {
                PeekNamedPipe(
                    pipe.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut avail,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 || avail == 0 {
                break;
            }
            let want = (avail as usize).min(self.buf.len());
            // Hay `avail` bytes disponibles: esta lectura no bloquea.
            match pipe.read(&mut self.buf[..want]) {
                Ok(0) | Err(_) => break,
                Ok(n) => self.csv.feed(&self.buf[..n]),
            }
        }
    }
}

impl Source for PresentMon {
    fn id(&self) -> SourceId {
        SourceId::GameFps
    }

    /// Solo busca el ejecutable: el módulo viene apagado y no se lanza nada aquí. Con Atalaya
    /// elevada no se usa (ver la nota de seguridad arriba).
    fn probe(&mut self, _: &mut Snapshot) -> bool {
        self.exe = if is_elevated() { None } else { find_exe() };
        self.exe.is_some()
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        out.fps.game = None;
        if self.child.is_none() {
            let retry_ok = self
                .failed_at
                .is_none_or(|t| now.saturating_duration_since(t) >= RETRY);
            if !retry_ok || !self.start() {
                self.failed_at.get_or_insert(now);
                out.fps.game_name = None;
                return;
            }
        }
        // PresentMon terminó por su cuenta (sin permisos para ETW, versión incompatible…).
        if let Some(c) = &mut self.child {
            if !matches!(c.try_wait(), Ok(None)) {
                self.child = None;
                self.pipe = None;
                self.failed_at = Some(now);
                out.fps.game_name = None;
                return;
            }
        }
        self.failed_at = None;
        self.drain();
        match self.csv.take(foreground_pid()) {
            Some((fps, name)) => {
                out.fps.game = Some(fps);
                if out.fps.game_name.as_deref() != Some(name.as_str()) {
                    out.fps.game_name = Some(name);
                }
            }
            None => out.fps.game_name = None,
        }
    }

    fn idle(&mut self) {
        self.stop();
    }
}

impl Drop for PresentMon {
    fn drop(&mut self) {
        self.stop();
    }
}
