//! Lectura y escritura de las preferencias. Solo se escribe cuando el usuario cambia algo; el
//! uso normal no toca el disco.

use std::io;
use std::path::{Path, PathBuf};

use atalaya_core::Settings;

/// `~/.config/atalaya/config.toml` (o `$XDG_CONFIG_HOME`) en Linux; `%APPDATA%\atalaya\config.toml`
/// en Windows.
pub fn default_path() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from)?;
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("atalaya").join("config.toml"))
}

/// Archivo ausente o ilegible → valores por defecto.
pub fn load(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .map(|t| Settings::parse(&t))
        .unwrap_or_default()
}

/// Escribe en un archivo temporal y lo renombra, para no dejar un archivo a medias.
pub fn save(path: &Path, s: &Settings) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, s.to_toml())?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use atalaya_core::{ThemePref, Widget};

    #[test]
    fn missing_file_gives_defaults_and_save_round_trips() {
        let dir = std::env::temp_dir().join(format!("atalaya-store-{}", std::process::id()));
        let path = dir.join("sub").join("config.toml");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(&path), Settings::default());

        let mut s = Settings::default();
        s.theme = ThemePref::Light;
        s.set_widget(Widget::Network, false);
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s);
        assert!(!path.with_extension("toml.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
