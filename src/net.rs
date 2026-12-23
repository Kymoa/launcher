//! Réseau et remplacement de fichiers, avec `curl.exe` (fourni avec Windows). Rien n'est envoyé.

use std::path::{Path, PathBuf};
use std::process::Command;

pub fn creer_commande(prog: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(prog);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

pub fn curl(args: &[&str]) -> Result<String, String> {
    let prog: PathBuf = std::env::var("SystemRoot")
        .map(|r| PathBuf::from(r).join("System32").join("curl.exe"))
        .unwrap_or_else(|_| "curl".into());
    let out = creer_commande(prog)
        .args(args)
        .output()
        .map_err(|e| format!("curl introuvable : {e}"))?;
    if !out.status.success() {
        return Err("Connexion impossible à GitHub. Vérifie Internet.".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Étiquette de la dernière version publiée (l'adresse « latest » redirige vers elle).
pub fn latest_tag(repo: &str) -> Result<String, String> {
    let url = curl(&[
        "-sSIL",
        "--max-time",
        "30",
        "-o",
        "NUL",
        "-w",
        "%{url_effective}",
        &format!("https://github.com/{repo}/releases/latest"),
    ])?;
    tag_from_url(&url).ok_or_else(|| "Aucune version publiée.".into())
}

/// « …/releases/tag/v1.2.3 » → « v1.2.3 » (uniquement si c'est une vraie version).
pub fn tag_from_url(url: &str) -> Option<String> {
    let (_, t) = url.rsplit_once("/tag/")?;
    crate::version::parse(t).map(|_| t.to_string())
}

/// Vrai si le programme est en cours d'exécution : Windows refuse d'ouvrir en écriture un .exe lancé.
pub fn is_running(exe: &Path) -> bool {
    exe.exists() && std::fs::OpenOptions::new().write(true).open(exe).is_err()
}

/// `p` avec `ext` ajouté au bout (« X.exe » → « X.exe.old »).
pub fn nom(p: &Path, ext: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(ext);
    PathBuf::from(s)
}

/// Télécharge `asset` de la version `tag` de `repo` et le met à la place de `target`.
/// Windows permet de renommer un programme lancé, pas de l'écraser : l'ancien devient « .old ».
/// `name` sert aux messages. Rien n'est abîmé si une étape échoue.
pub fn install_exe(
    target: &Path,
    name: &str,
    repo: &str,
    asset: &str,
    tag: &str,
    check_running: bool,
) -> Result<(), String> {
    crate::version::parse(tag).ok_or("Version invalide.")?;
    if check_running && is_running(target) {
        return Err(format!("{name} est ouvert : ferme-le, puis réessaie."));
    }
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Dossier impossible à créer : {e}"))?;
    }
    let new = nom(target, ".new");
    let old = nom(target, ".old");
    let result = (|| {
        let url = format!("https://github.com/{repo}/releases/download/{tag}/{asset}");
        curl(&[
            "-fsSL",
            "--max-time",
            "900",
            "-o",
            &new.to_string_lossy(),
            &url,
        ])
        .map_err(|_| {
            "Téléchargement impossible (connexion, ou dossier protégé en écriture).".to_string()
        })?;
        let mut head = [0u8; 2];
        let len = std::fs::metadata(&new)
            .map_err(|e| format!("Lecture impossible : {e}"))?
            .len();
        std::io::Read::read_exact(
            &mut std::fs::File::open(&new).map_err(|e| format!("Lecture impossible : {e}"))?,
            &mut head,
        )
        .map_err(|_| "Le fichier téléchargé est incomplet.".to_string())?;
        if len < 1_000_000 || &head != b"MZ" {
            return Err("Le fichier téléchargé est incomplet.".to_string());
        }
        if target.exists() {
            let _ = std::fs::remove_file(&old);
            std::fs::rename(target, &old)
                .map_err(|_| format!("Remplacement impossible : {name} est sans doute ouvert."))?;
        }
        std::fs::rename(&new, target).map_err(|e| {
            let _ = std::fs::rename(&old, target);
            format!("Remplacement impossible : {e}")
        })?;
        let _ = std::fs::remove_file(&old); // échoue si l'ancien tourne encore : nettoyé au prochain démarrage
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    result
}

/// Au démarrage : supprime l'ancien launcher laissé par une mise à jour.
pub fn cleanup_old(exe: &Path) {
    let old = nom(exe, ".old");
    if old.exists() {
        std::thread::spawn(move || {
            for _ in 0..10 {
                if std::fs::remove_file(&old).is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etiquette_depuis_adresse() {
        assert_eq!(
            tag_from_url("https://github.com/Kymoa/spodeeze/releases/tag/v0.16.0"),
            Some("v0.16.0".into())
        );
        assert_eq!(tag_from_url("https://github.com/Kymoa/x/releases"), None);
        assert_eq!(
            tag_from_url("https://github.com/Kymoa/x/releases/tag/nightly"),
            None
        );
    }

    #[test]
    fn detecte_un_programme_ouvert() {
        let d = std::env::temp_dir().join(format!("launcher-run-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join("copie.exe");
        let cmd = std::env::var("SystemRoot").unwrap() + "\\System32\\ping.exe";
        std::fs::copy(cmd, &exe).unwrap();
        assert!(!is_running(&exe));
        let mut child = creer_commande(&exe)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(is_running(&exe));
        let _ = child.kill();
        let _ = child.wait();
        assert!(!is_running(&exe));
        assert!(!is_running(&d.join("absent.exe")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn refuse_si_ouvert_sans_rien_abimer() {
        let d = std::env::temp_dir().join(format!("launcher-busy-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join("copie.exe");
        std::fs::copy(
            std::env::var("SystemRoot").unwrap() + "\\System32\\ping.exe",
            &exe,
        )
        .unwrap();
        let mut child = creer_commande(&exe)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let err = install_exe(
            &exe,
            "Copie",
            "Kymoa/spodeeze",
            "Spodeeze.exe",
            "v0.16.0",
            true,
        )
        .unwrap_err();
        assert!(err.contains("ouvert"), "{err}");
        assert!(exe.exists() && !nom(&exe, ".new").exists() && !nom(&exe, ".old").exists());
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Essai réel (réseau) sur un faux programme : `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn telecharge_et_remplace() {
        let d = std::env::temp_dir().join(format!("launcher-maj-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join("Spodeeze.exe");
        std::fs::write(&exe, b"ancien").unwrap();
        let tag = latest_tag("Kymoa/spodeeze").unwrap();
        install_exe(
            &exe,
            "Spodeeze",
            "Kymoa/spodeeze",
            "Spodeeze.exe",
            &tag,
            true,
        )
        .unwrap();
        assert!(std::fs::read(&exe).unwrap().starts_with(b"MZ"));
        assert!(!nom(&exe, ".new").exists());
        assert!(
            !nom(&exe, ".old").exists(),
            "l'ancien fichier devrait être nettoyé"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Dépôt sans version publiée (ou inexistant) : message clair, pas de plantage.
    #[test]
    #[ignore]
    fn depot_sans_version() {
        let e = latest_tag("Kymoa/depot-qui-n-existe-pas").unwrap_err();
        assert!(
            e.contains("Aucune version") || e.contains("Connexion"),
            "{e}"
        );
    }

    /// Mauvaise version : erreur réseau claire, fichier existant intact.
    #[test]
    #[ignore]
    fn echec_reseau_ne_touche_a_rien() {
        let d = std::env::temp_dir().join(format!("launcher-echec-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join("Spodeeze.exe");
        std::fs::write(&exe, b"ancien").unwrap();
        assert!(install_exe(
            &exe,
            "Spodeeze",
            "Kymoa/spodeeze",
            "Spodeeze.exe",
            "v99.0.0",
            true
        )
        .is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"ancien");
        assert!(!nom(&exe, ".new").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// « 0.16.0.0 » ou « 0.16.0 » (champ FileVersion d'un .exe) → « 0.16.0 ».
pub fn normalize_file_version(s: &str) -> Option<String> {
    let s = s.trim();
    let s = s
        .strip_suffix(".0")
        .filter(|r| r.matches('.').count() == 2)
        .unwrap_or(s);
    crate::version::parse(s).map(|_| s.to_string())
}

/// Sortie d'un petit script PowerShell sans fenêtre ; les valeurs passent par des variables d'environnement.
pub fn powershell(script: &str, envs: &[(&str, &Path)]) -> Result<String, String> {
    let out = creer_commande("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .envs(envs.iter().copied())
        .output()
        .map_err(|e| format!("PowerShell introuvable : {e}"))?;
    if !out.status.success() {
        return Err("Commande PowerShell refusée.".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Version inscrite dans le .exe lui-même (fiable même si l'appli s'est mise à jour toute seule).
pub fn exe_version(exe: &Path) -> Option<String> {
    let out = powershell(
        "(Get-Item -LiteralPath $env:LNCH_EXE).VersionInfo.FileVersion",
        &[("LNCH_EXE", exe)],
    )
    .ok()?;
    normalize_file_version(&out)
}

#[cfg(test)]
mod tests_version_exe {
    use super::*;

    #[test]
    fn version_de_fichier() {
        assert_eq!(
            normalize_file_version("0.16.0.0\r\n").as_deref(),
            Some("0.16.0")
        );
        assert_eq!(normalize_file_version("0.16.0").as_deref(), Some("0.16.0"));
        assert_eq!(normalize_file_version("1.2.3.4"), None);
        assert_eq!(normalize_file_version(""), None);
        assert_eq!(normalize_file_version("n/a"), None);
    }
}

/// Boîte de dialogue Windows « choisir un dossier ». `None` si l'utilisateur annule.
pub fn pick_folder(start: &Path) -> Option<PathBuf> {
    let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; \
        Add-Type -AssemblyName System.Windows.Forms; \
        $d=New-Object System.Windows.Forms.FolderBrowserDialog; \
        $d.Description='Dossier où installer les applications'; \
        $d.ShowNewFolderButton=$true; \
        if ($env:LNCH_START -and (Test-Path -LiteralPath $env:LNCH_START)) { $d.SelectedPath=$env:LNCH_START }; \
        if ($d.ShowDialog() -eq 'OK') { [Console]::Out.Write($d.SelectedPath) }";
    let out = creer_commande("powershell.exe")
        .args(["-NoProfile", "-STA", "-Command", script])
        .env("LNCH_START", start)
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

/// Télécharge un logo PNG (2 Mo au plus) vers `dest`, sans toucher à l'ancien en cas d'échec.
pub fn download_icon(url: &str, dest: &Path) -> Result<(), String> {
    if let Some(d) = dest.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = dest.with_extension("png.new");
    let t = tmp.to_string_lossy().into_owned();
    curl(&[
        "-fsSL",
        "--max-time",
        "30",
        "--max-filesize",
        "2000000",
        "-o",
        &t,
        url,
    ])?;
    let ok = std::fs::read(&tmp)
        .map(|b| b.len() > 100 && b.starts_with(&[0x89, b'P', b'N', b'G']))
        .unwrap_or(false);
    if !ok {
        let _ = std::fs::remove_file(&tmp);
        return Err("logo invalide".into());
    }
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
}
