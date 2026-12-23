//! Désinstallation d'une appli. Le dossier de données n'est supprimé que sur demande explicite.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Un nom de dossier simple : pas de séparateur, pas de « .. », pas de caractère interdit.
pub fn simple_folder_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && !s.starts_with('.')
        && !s.ends_with(' ')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
}

/// Le dossier `name` appartient-il à l'appli `id` ? Il doit porter son nom, en entier (« Mon App »
/// pour `mon-app`) ou entre deux points (« com.tierlist.app » pour `tierlist`).
pub fn belongs_to(name: &str, id: &str) -> bool {
    // Dossiers partagés de Windows, et celui du launcher : jamais, quel que soit l'id
    const RESERVED: [&str; 7] = [
        "microsoft",
        "windows",
        "packages",
        "programs",
        "temp",
        "connecteddevicesplatform",
        "launcher",
    ];
    let norm = |s: &str| -> String {
        s.chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let (full, id) = (norm(name), norm(id));
    !id.is_empty()
        && !RESERVED.contains(&full.as_str())
        && (full == id || name.split('.').any(|part| norm(part) == id))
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
        let p = crate::net::nom(exe, e);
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

/// Supprime un dossier de données (définitif). `dir` doit venir de `data_dir`.
/// Une appli tout juste fermée peut garder un fichier ouvert : on réessaie pendant `patience`.
pub fn remove_data(dir: &Path, patience: Duration) -> Result<(), String> {
    let start = Instant::now();
    loop {
        if !dir.exists() {
            return Ok(());
        }
        match std::fs::remove_dir_all(dir) {
            Ok(()) => return Ok(()),
            Err(e) if start.elapsed() >= patience => {
                return Err(format!("Données non supprimées ({}) : {e}", dir.display()))
            }
            Err(_) => std::thread::sleep(Duration::from_millis(300)),
        }
    }
}

/// Désinstalle l'appli, avec les dossiers `data` s'il y en a. Les données partent d'abord : si
/// elles résistent, l'appli reste installée et on peut réessayer depuis le launcher.
pub fn uninstall(
    exe: &Path,
    name: &str,
    data: &[PathBuf],
    patience: Duration,
) -> Result<(), String> {
    if crate::net::is_running(exe) {
        return Err(format!("{name} est ouverte : ferme-la d'abord."));
    }
    for d in data {
        remove_data(d, patience)
            .map_err(|e| format!("{name} n'est pas désinstallée, réessaie. {e}"))?;
    }
    remove_app(exe, name)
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

        remove_data(&donnees, Duration::ZERO).unwrap();
        assert!(!donnees.exists());
        remove_data(&donnees, Duration::ZERO).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dossier_au_nom_de_l_appli() {
        for (name, id) in [
            ("Spodeeze", "spodeeze"),
            ("com.tierlist.app", "tierlist"),
            ("Mon App", "mon-app"),
        ] {
            assert!(belongs_to(name, id), "{name} / {id}");
        }
        for (name, id) in [
            ("Microsoft", "spodeeze"),
            ("Microsoft", "microsoft"),
            ("Microsoft", "soft"),
            ("Launcher", "launcher"),
            ("Temp", "temp"),
            ("Spodeeze2", "spodeeze"),
            ("Spodeeze", "-"),
        ] {
            assert!(!belongs_to(name, id), "{name} / {id}");
        }
    }

    #[test]
    fn donnees_bloquees_puis_nouvel_essai() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = std::env::temp_dir().join(format!("launcher-bloque-{}", std::process::id()));
        let (a, b) = (d.join("local"), d.join("roaming"));
        let exe = d.join("app").join("X.exe");
        for p in [&a, &b, &d.join("app")] {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(&exe, "x").unwrap();
        std::fs::write(b.join("pack"), "x").unwrap();
        let verrou = a.join("verrou");
        let ouvrir = || {
            std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .share_mode(0)
                .open(&verrou)
                .unwrap()
        };
        let data = [a.clone(), b.clone()];

        // fichier tenu ouvert : échec, mais l'appli reste pour pouvoir réessayer
        let f = ouvrir();
        let e = uninstall(&exe, "X", &data, Duration::ZERO).unwrap_err();
        assert!(e.contains("réessaie"), "{e}");
        assert!(exe.exists());
        drop(f);

        // libéré pendant l'attente : tout part, les deux dossiers compris
        let f = ouvrir();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            drop(f);
        });
        uninstall(&exe, "X", &data, Duration::from_secs(5)).unwrap();
        t.join().unwrap();
        assert!(!exe.exists() && !a.exists() && !b.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
