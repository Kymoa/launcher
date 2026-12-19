//! Dossiers du launcher et mémoire des versions installées.

use crate::catalog::App;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// `%LOCALAPPDATA%\Launcher` (ou `LAUNCHER_HOME`, pour les essais).
pub fn home() -> PathBuf {
    if let Some(h) = std::env::var_os("LAUNCHER_HOME") {
        return PathBuf::from(h);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Launcher")
}

pub fn exe_path(home: &Path, app: &App) -> PathBuf {
    home.join("apps").join(&app.id).join(&app.asset)
}

pub fn cache_path(home: &Path) -> PathBuf {
    home.join("catalog.json")
}

/// Fichier où une appli écrit sa couleur (« #RRGGBB ») quand l'utilisateur la change chez elle.
pub fn accent_path(home: &Path, id: &str) -> PathBuf {
    home.join("accents").join(format!("{id}.txt"))
}

/// Texte d'un petit fichier : UTF-8 (avec ou sans BOM) ou UTF-16 (PowerShell 5 écrit ainsi avec « > »).
pub fn decode_text(b: &[u8]) -> Option<String> {
    let s = if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        let le = b[0] == 0xFF;
        let units: Vec<u16> = b[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| {
                if le {
                    u16::from_le_bytes(*c)
                } else {
                    u16::from_be_bytes(*c)
                }
            })
            .collect();
        String::from_utf16(&units).ok()?
    } else {
        String::from_utf8(b.to_vec()).ok()?
    };
    Some(s.trim_start_matches('\u{feff}').to_string())
}

/// Couleur écrite par l'appli (64 octets au plus sont lus, le reste est ignoré).
pub fn read_accent(home: &Path, id: &str) -> Option<String> {
    use std::io::Read;
    let mut buf = Vec::new();
    std::fs::File::open(accent_path(home, id))
        .ok()?
        .take(64)
        .read_to_end(&mut buf)
        .ok()?;
    decode_text(&buf)
}

fn installed_path(home: &Path) -> PathBuf {
    home.join("installed.json")
}

/// id → version installée (sans « v »).
pub fn load(home: &Path) -> HashMap<String, String> {
    std::fs::read_to_string(installed_path(home))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(home: &Path, map: &HashMap<String, String>) -> Result<(), String> {
    std::fs::create_dir_all(home).map_err(|e| format!("Enregistrement impossible : {e}"))?;
    let json = serde_json::to_string_pretty(map).map_err(|e| e.to_string())?;
    let tmp = home.join("installed.json.tmp");
    std::fs::write(&tmp, json)
        .and_then(|_| std::fs::rename(&tmp, installed_path(home)))
        .map_err(|e| format!("Enregistrement impossible : {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_memorisees() {
        let d = std::env::temp_dir().join(format!("launcher-store-{}", std::process::id()));
        assert!(load(&d).is_empty());
        let mut m = HashMap::new();
        m.insert("spodeeze".to_string(), "0.16.0".to_string());
        save(&d, &m).unwrap();
        assert_eq!(load(&d), m);
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod tests_accent {
    use super::*;

    #[test]
    fn couleur_ecrite_par_l_appli() {
        let d = std::env::temp_dir().join(format!("launcher-acc-{}", std::process::id()));
        assert_eq!(read_accent(&d, "x"), None);
        std::fs::create_dir_all(d.join("accents")).unwrap();
        std::fs::write(accent_path(&d, "x"), "#112233\n").unwrap();
        assert_eq!(read_accent(&d, "x").as_deref(), Some("#112233\n"));
        std::fs::write(accent_path(&d, "gros"), vec![b'a'; 10_000]).unwrap();
        assert_eq!(read_accent(&d, "gros").unwrap().len(), 64);
        std::fs::write(accent_path(&d, "bom"), b"\xEF\xBB\xBF#112233").unwrap();
        assert_eq!(read_accent(&d, "bom").as_deref(), Some("#112233"));
        let u16: Vec<u8> = [0xFFu8, 0xFE]
            .into_iter()
            .chain("#112233\r\n".encode_utf16().flat_map(|u| u.to_le_bytes()))
            .collect();
        std::fs::write(accent_path(&d, "u16"), u16).unwrap();
        assert_eq!(
            crate::catalog::parse_accent(&read_accent(&d, "u16").unwrap()),
            Some((0x11, 0x22, 0x33))
        );
        std::fs::write(accent_path(&d, "binaire"), [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(
            read_accent(&d, "binaire").and_then(|s| crate::catalog::parse_accent(&s)),
            None
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
