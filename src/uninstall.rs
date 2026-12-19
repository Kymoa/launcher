//! Désinstallation d'une appli. Le dossier de données n'est supprimé que sur demande explicite.

use std::path::{Path, PathBuf};

/// Un nom de dossier simple : pas de séparateur, pas de « .. », pas de caractère interdit.
pub fn simple_folder_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && !s.starts_with('.')
        && !s.ends_with(' ')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
}

/// `%APPDATA%\Nom` ou `%LOCALAPPDATA%\Nom` (rien d'autre) -> dossier réel.
pub fn data_dir(spec: &str, appdata: &Path, localappdata: &Path) -> Option<PathBuf> {
    let (root, name) = match spec.strip_prefix("%LOCALAPPDATA%\\") {
        Some(n) => (localappdata, n),
        None => (appdata, spec.strip_prefix("%APPDATA%\\")?),
    };
    if !simple_folder_name(name) || !root.is_absolute() {
        return None;
    }
    Some(root.join(name))
}

/// Même chose avec les vrais dossiers de l'utilisateur.
pub fn data_dir_real(spec: &str) -> Option<PathBuf> {
    let a = PathBuf::from(std::env::var_os("APPDATA")?);
    let l = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    data_dir(spec, &a, &l)
}

/// Supprime le .exe de l'appli (et ses restes `.old` / `.new`), puis son dossier s'il est vide.
/// Refuse si l'appli est ouverte. Ne touche jamais aux données de l'appli.
pub fn remove_app(exe: &Path, name: &str) -> Result<(), String> {
    if crate::net::is_running(exe) {
        return Err(format!("{name} est ouverte : ferme-la d'abord."));
    }
    for e in ["", ".old", ".new"] {
        let mut p = exe.as_os_str().to_owned();
        p.push(e);
        let p = PathBuf::from(p);
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(format!("Suppression impossible ({}) : {err}", p.display())),
        }
    }
    if let Some(d) = exe.parent() {
        let _ = std::fs::remove_dir(d); // seulement s'il est vide
    }
    Ok(())
}

/// Supprime le dossier de données (définitif). `dir` doit venir de `data_dir`.
pub fn remove_data(dir: &Path) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    std::fs::remove_dir_all(dir).map_err(|e| format!("Données non supprimées : {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dossiers_de_donnees_surs() {
        let a = Path::new("C:\\Users\\x\\AppData\\Roaming");
        let l = Path::new("C:\\Users\\x\\AppData\\Local");
        assert_eq!(
            data_dir("%APPDATA%\\Spodeeze", a, l),
            Some(a.join("Spodeeze"))
        );
        assert_eq!(
            data_dir("%LOCALAPPDATA%\\Mon App", a, l),
            Some(l.join("Mon App"))
        );
        for bad in [
            "",
            "Spodeeze",
            "C:\\Windows",
            "%APPDATA%\\",
            "%APPDATA%\\..",
            "%APPDATA%\\..\\..\\Windows",
            "%APPDATA%\\a\\b",
            "%APPDATA%\\a/b",
            "%APPDATA%\\.cache",
            "%APPDATA%\\a:b",
            "%USERPROFILE%\\Documents",
        ] {
            assert_eq!(data_dir(bad, a, l), None, "{bad}");
        }
    }

    #[test]
    fn desinstallation_et_donnees() {
        let d = std::env::temp_dir().join(format!("launcher-unins-{}", std::process::id()));
        let app = d.join("apps").join("x");
        std::fs::create_dir_all(&app).unwrap();
        let exe = app.join("X.exe");
        std::fs::write(&exe, "x").unwrap();
        std::fs::write(app.join("X.exe.old"), "x").unwrap();
        let donnees = d.join("data");
        std::fs::create_dir_all(donnees.join("sous")).unwrap();
        std::fs::write(donnees.join("sous").join("a.db"), "x").unwrap();

        remove_app(&exe, "X").unwrap();
        assert!(
            !exe.exists() && !app.exists(),
            "exe et dossier vide retirés"
        );
        assert!(
            donnees.join("sous").join("a.db").exists(),
            "données intactes"
        );
        remove_app(&exe, "X").unwrap(); // déjà fait : sans erreur

        remove_data(&donnees).unwrap();
        assert!(!donnees.exists());
        remove_data(&donnees).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }
}
