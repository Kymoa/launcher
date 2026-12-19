//! Raccourci sur le Bureau (PowerShell + WScript.Shell). N'écrase jamais un raccourci existant.

use crate::net::creer_commande;
use std::path::{Path, PathBuf};

fn powershell(script: &str, envs: &[(&str, &Path)]) -> Result<String, String> {
    let mut cmd = creer_commande("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ]);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("PowerShell introuvable : {e}"))?;
    if !out.status.success() {
        return Err("Raccourci impossible à créer.".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Dossier Bureau (suit la redirection OneDrive). `LAUNCHER_DESKTOP` le remplace pour les essais.
pub fn desktop() -> Result<PathBuf, String> {
    if let Some(d) = std::env::var_os("LAUNCHER_DESKTOP") {
        return Ok(PathBuf::from(d));
    }
    let s = powershell(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Environment]::GetFolderPath('Desktop')",
        &[],
    )?;
    if s.is_empty() {
        Err("Bureau introuvable.".into())
    } else {
        Ok(PathBuf::from(s))
    }
}

/// Crée `<dossier>\<nom>.lnk`. `Ok(false)` : un raccourci de ce nom existe déjà, il n'est pas touché.
pub fn create(dir: &Path, name: &str, target: &Path) -> Result<bool, String> {
    let lnk = dir.join(format!("{name}.lnk"));
    if lnk.exists() {
        return Ok(false);
    }
    let workdir = target.parent().unwrap_or(Path::new("."));
    powershell(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:LNK_PATH); $s.TargetPath=$env:LNK_TARGET; $s.WorkingDirectory=$env:LNK_DIR; $s.Save()",
        &[("LNK_PATH", &lnk), ("LNK_TARGET", target), ("LNK_DIR", workdir)],
    )?;
    if lnk.exists() {
        Ok(true)
    } else {
        Err("Raccourci impossible à créer.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cree_sans_ecraser() {
        let d = std::env::temp_dir().join(format!("launcher-lnk-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let cible = d.join("App.exe");
        std::fs::write(&cible, b"x").unwrap();
        assert_eq!(create(&d, "App", &cible), Ok(true));
        let avant = std::fs::read(d.join("App.lnk")).unwrap();
        assert_eq!(create(&d, "App", &cible), Ok(false));
        assert_eq!(std::fs::read(d.join("App.lnk")).unwrap(), avant);
        // Un raccourci de l'utilisateur est respecté tel quel
        std::fs::write(d.join("Perso.lnk"), b"a moi").unwrap();
        assert_eq!(create(&d, "Perso", &cible), Ok(false));
        assert_eq!(std::fs::read(d.join("Perso.lnk")).unwrap(), b"a moi");
        let _ = std::fs::remove_dir_all(&d);
    }
}
