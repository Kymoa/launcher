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
