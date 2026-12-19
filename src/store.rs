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

/// `base` = dossier d installation des applications (voir `apps_dir`).
pub fn exe_path(base: &Path, app: &App) -> PathBuf {
    base.join(&app.id).join(&app.asset)
}

/// Les versions 0.1.5 à 0.1.10 installaient par erreur dans `apps\apps\<id>` : on remet en place.
pub fn migrate_nested(base: &Path, apps: &[App]) {
    let nested = base.join("apps");
    if !nested.is_dir() {
        return;
    }
    for a in apps {
        let (from, to) = (nested.join(&a.id), base.join(&a.id));
        if from.is_dir() && !to.exists() {
            let _ = std::fs::rename(&from, &to);
        }
    }
    let _ = std::fs::remove_dir(&nested); // seulement s il est vide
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

/// Réglages choisis par l'utilisateur (`settings.json`).
#[derive(Clone, serde::Serialize, serde::Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    /// Dossier où les applications sont installées ; vide = dossier par défaut.
    pub apps_dir: Option<String>,
    /// Taille de l interface : "auto", "100", "125" ou "150" (%).
    pub ui_scale: String,
    pub start_fullscreen: bool,
    /// Retenir la taille et la position de la fenêtre.
    pub remember_window: bool,
    pub window: Option<WindowState>,
    /// Après « Lancer » : "keep", "minimize" ou "close".
    pub after_launch: String,
    pub reduce_motion: bool,
}

/// Taille et position de la fenêtre (pixels physiques).
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Debug)]
pub struct WindowState {
    pub w: u32,
    pub h: u32,
    pub x: i32,
    pub y: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            apps_dir: None,
            ui_scale: "auto".into(),
            start_fullscreen: false,
            remember_window: true,
            window: None,
            after_launch: "keep".into(),
            reduce_motion: false,
        }
    }
}

fn settings_path(home: &Path) -> PathBuf {
    home.join("settings.json")
}

pub fn load_settings(home: &Path) -> Settings {
    std::fs::read_to_string(settings_path(home))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_settings(home: &Path, s: &Settings) -> Result<(), String> {
    std::fs::create_dir_all(home).map_err(|e| format!("Enregistrement impossible : {e}"))?;
    let json = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    let tmp = home.join("settings.json.tmp");
    std::fs::write(&tmp, json)
        .and_then(|_| std::fs::rename(&tmp, settings_path(home)))
        .map_err(|e| format!("Enregistrement impossible : {e}"))
}

/// Dossier d'installation : celui choisi (s'il est valide), sinon `<home>\apps`.
pub fn apps_dir(home: &Path, s: &Settings) -> PathBuf {
    match s.apps_dir.as_deref().map(str::trim) {
        Some(d) if !d.is_empty() && Path::new(d).is_absolute() => PathBuf::from(d),
        _ => home.join("apps"),
    }
}

#[cfg(test)]
mod tests_settings {
    use super::*;

    #[test]
    fn dossier_d_installation() {
        let d = std::env::temp_dir().join(format!("launcher-set-{}", std::process::id()));
        assert_eq!(load_settings(&d), Settings::default());
        assert_eq!(apps_dir(&d, &Settings::default()), d.join("apps"));
        let s = Settings {
            apps_dir: Some(d.join("choisi").to_string_lossy().into_owned()),
            ..Settings::default()
        };
        save_settings(&d, &s).unwrap();
        assert_eq!(load_settings(&d), s);
        assert_eq!(apps_dir(&d, &s), d.join("choisi"));
        // un chemin relatif ou vide est ignoré
        for bad in ["", "  ", "relatif\\x"] {
            let s = Settings {
                apps_dir: Some(bad.into()),
                ..Settings::default()
            };
            assert_eq!(apps_dir(&d, &s), d.join("apps"));
        }
        std::fs::write(settings_path(&d), "pas du json").unwrap();
        assert_eq!(load_settings(&d), Settings::default());
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// Logo d'une appli, mis en cache après téléchargement.
pub fn icon_path(home: &Path, id: &str) -> PathBuf {
    home.join("icons").join(format!("{id}.png"))
}

#[cfg(test)]
mod tests_settings_compat {
    use super::*;

    #[test]
    fn ancien_fichier_de_reglages_garde_le_dossier() {
        let d = std::env::temp_dir().join(format!("launcher-compat-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // fichier écrit par la v0.1.x : un seul champ
        std::fs::write(settings_path(&d), r#"{"apps_dir":"D:\\Jeux"}"#).unwrap();
        let s = load_settings(&d);
        assert_eq!(s.apps_dir.as_deref(), Some("D:\\Jeux"));
        assert_eq!(s.ui_scale, "auto");
        assert!(s.remember_window);
        assert_eq!(s.after_launch, "keep");
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod tests_migration {
    use super::*;

    #[test]
    fn reprise_des_installations_imbriquees() {
        let d = std::env::temp_dir().join(format!("launcher-mig-{}", std::process::id()));
        let apps = crate::catalog::embedded();
        let a = &apps[0];
        let base = d.join("apps");
        let faux = base.join("apps").join(&a.id);
        std::fs::create_dir_all(&faux).unwrap();
        std::fs::write(faux.join(&a.asset), "x").unwrap();
        assert!(!exe_path(&base, a).exists());
        migrate_nested(&base, &apps);
        assert!(exe_path(&base, a).exists());
        assert!(!base.join("apps").exists());
        migrate_nested(&base, &apps); // deuxième passage : rien ne change
        assert!(exe_path(&base, a).exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
