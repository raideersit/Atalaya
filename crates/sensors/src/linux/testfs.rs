//! sysfs falso para tests: un árbol de directorios temporal que se borra al terminar.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct FakeFs(PathBuf);

impl FakeFs {
    pub fn new(tag: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "atalaya-test-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn root(&self) -> &Path {
        &self.0
    }

    /// Escribe (o reescribe en el sitio, como hace el kernel) un archivo.
    pub fn file(&self, rel: &str, content: &str) {
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, format!("{content}\n")).unwrap();
    }

    /// Enlace simbólico `rel` → `target` (ruta relativa a la raíz). Simula `device/driver`.
    pub fn link(&self, rel: &str, target: &str) {
        let t = self.0.join(target);
        std::fs::create_dir_all(&t).unwrap();
        let p = self.0.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(t, p).unwrap();
    }
}

impl Drop for FakeFs {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
