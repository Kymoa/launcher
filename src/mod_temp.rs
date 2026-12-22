//! TEMPORAIRE (0.2.3) : bouton qui installe ou met à jour le mod Téléchargement de Spodeeze.
//! À retirer, avec son bouton, à la version suivante du launcher.
//! Le paquet n'est pas dans le dépôt : il est joint à la version GitHub du launcher.

use crate::net;
use std::path::{Path, PathBuf};

const PAQUET: &str = "yt-dlp.spmod";
const TAILLE: u64 = 23_441_758;
const EMPREINTE: &str = "3d9445791db152f018c4b8eef9405cd984233445a4c67fef6f6efe64c2c2379a";

pub fn url() -> String {
    format!(
        "https://github.com/{}/releases/download/v{}/{PAQUET}",
        crate::SELF_REPO,
        crate::VERSION
    )
}

pub fn mods_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Spodeeze").join("mods"))
}

/// Empreinte SHA-256, calculée par `certutil` (fourni avec Windows).
fn empreinte(fichier: &Path) -> Option<String> {
    let sortie = net::creer_commande("certutil")
        .arg("-hashfile")
        .arg(fichier)
        .arg("SHA256")
        .output()
        .ok()?;
    String::from_utf8_lossy(&sortie.stdout)
        .lines()
        .map(|l| l.replace(' ', "").to_lowercase())
        .find(|l| l.len() == 64 && l.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Télécharge le paquet, vérifie qu'il est exactement celui attendu, puis le met en place.
/// L'ancien est gardé en `.bak` (le premier seulement). Le fichier téléchargé porte la date
/// de maintenant : Spodeeze le décompressera à son prochain lancement.
pub fn install(url: &str, mods: &Path, taille: u64, attendu: &str) -> Result<(), String> {
    if !mods.is_dir() {
        return Err("Dossier des mods introuvable : lance Spodeeze une fois, puis réessaie.".into());
    }
    let dest = mods.join(PAQUET);
    let tmp = mods.join("yt-dlp.spmod.tmp");
    let bak = mods.join("yt-dlp.spmod.bak");
    let resultat = (|| {
        net::curl(&["-fsSL", "--max-time", "900", "-o", &tmp.to_string_lossy(), url])
            .map_err(|_| "Téléchargement du mod impossible. Vérifie Internet.".to_string())?;
        let recu = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
        if recu != taille || empreinte(&tmp).as_deref() != Some(attendu) {
            return Err("Le mod téléchargé est incomplet ou modifié : rien n'a été changé.".into());
        }
        let ecrit = |e: std::io::Error| format!("Mise à jour du mod impossible : {e}");
        if dest.exists() && !bak.exists() {
            std::fs::copy(&dest, &bak).map_err(ecrit)?;
        }
        std::fs::rename(&tmp, &dest).map_err(ecrit)
    })();
    if resultat.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    resultat
}

/// Le bouton : la vraie adresse et le vrai paquet.
pub fn install_published(mods: &Path) -> Result<(), String> {
    install(&url(), mods, TAILLE, EMPREINTE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remplace_seulement_le_bon_fichier() {
        let d = std::env::temp_dir().join(format!("launcher-mod-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mods = d.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let src = d.join("source.bin");
        std::fs::write(&src, b"nouveau").unwrap();
        std::fs::write(mods.join(PAQUET), b"ancien").unwrap();
        let url = format!("file:///{}", src.to_string_lossy().replace('\\', "/"));
        let bon = empreinte(&src).unwrap();

        // Mauvaise empreinte ou mauvaise taille : rien ne change.
        assert!(install(&url, &mods, 7, &"0".repeat(64)).is_err());
        assert!(install(&url, &mods, 8, &bon).is_err());
        assert_eq!(std::fs::read(mods.join(PAQUET)).unwrap(), b"ancien");
        assert!(!mods.join("yt-dlp.spmod.tmp").exists());

        install(&url, &mods, 7, &bon).unwrap();
        install(&url, &mods, 7, &bon).unwrap();
        assert_eq!(std::fs::read(mods.join(PAQUET)).unwrap(), b"nouveau");
        assert_eq!(std::fs::read(mods.join("yt-dlp.spmod.bak")).unwrap(), b"ancien");
        assert!(install(&url, &d.join("pas-la"), 7, &bon).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Essai réel, à lancer après la publication : `cargo test -- --ignored vrai_mod`.
    #[test]
    #[ignore]
    fn telecharge_le_vrai_mod() {
        let d = std::env::temp_dir().join(format!("launcher-vrai-mod-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        install_published(&d).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
    }
}
