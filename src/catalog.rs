//! Catalogue des applications (`apps.json`). Lu depuis GitHub ; secours : dernière copie
//! enregistrée, puis copie intégrée au programme.

use serde::Deserialize;
use std::path::{Path, PathBuf};

pub const REMOTE_URL: &str = "https://raw.githubusercontent.com/Kymoa/launcher/main/apps.json";
const EMBEDDED: &str = include_str!("../apps.json");

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// `proprietaire/nom`
    pub repo: String,
    /// Nom exact du .exe joint à chaque version
    pub asset: String,
    /// Couleur de l'appli, « #RRGGBB » (facultatif)
    #[serde(default)]
    pub accent: Option<String>,
    /// Adresse (https GitHub) d une image PNG pour le logo de l appli (facultatif)
    #[serde(default)]
    pub icon: Option<String>,
    /// Dossier de données de l appli, à proposer de supprimer à la désinstallation :
    /// "%APPDATA%\\Nom" ou "%LOCALAPPDATA%\\Nom" (facultatif)
    #[serde(default)]
    pub data: Option<String>,
    /// Autres dossiers de données, même format. Champ à part : les launchers jusqu'à la 0.2.4
    /// ne savent lire qu'un seul texte dans `data`, et ignorent ce champ-ci.
    #[serde(default)]
    pub data_extra: Vec<String>,
}

impl App {
    /// Dossiers de données de l'appli qui existent sur ce PC.
    pub fn data_dirs(&self) -> Vec<PathBuf> {
        self.data
            .iter()
            .chain(&self.data_extra)
            .filter_map(|s| crate::uninstall::data_dir_real(s))
            .filter(|d| d.exists())
            .collect()
    }
}

#[derive(Deserialize)]
struct File {
    apps: Vec<serde_json::Value>,
}

fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !s.starts_with('.')
}

/// Le catalogue vient d'Internet : on refuse tout ce qui pourrait sortir du dossier d'installation.
fn valid(a: &App) -> bool {
    let repo_ok = a
        .repo
        .split_once('/')
        .is_some_and(|(o, n)| safe_name(o) && safe_name(n) && !n.contains('/'));
    a.id.len() <= 40
        && a.id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && !a.id.is_empty()
        && !a.name.trim().is_empty()
        && repo_ok
        && safe_name(&a.asset)
        && a.asset.to_ascii_lowercase().ends_with(".exe")
}

/// Le logo vient d Internet : seules les adresses https de GitHub sont acceptées.
fn icon_ok(u: &str) -> bool {
    (u.starts_with("https://raw.githubusercontent.com/") || u.starts_with("https://github.com/"))
        && u.len() <= 300
        && u.chars()
            .all(|c| c.is_ascii_graphic() && c != '"' && c != '\'')
}

/// Dossier de données acceptable : un seul dossier, qui porte le nom de l'appli.
fn data_ok(spec: &str, id: &str) -> bool {
    let c = Path::new("C:\\");
    crate::uninstall::data_dir(spec, c, c)
        .and_then(|d| Some(d.file_name()?.to_string_lossy().into_owned()))
        .is_some_and(|name| crate::uninstall::belongs_to(&name, id))
}

/// Lit un catalogue ; les entrées invalides sont ignorées. Erreur s'il n'en reste aucune.
pub fn parse(json: &str) -> Result<Vec<App>, String> {
    let file: File =
        serde_json::from_str(json).map_err(|e| format!("catalogue illisible : {e}"))?;
    let mut apps: Vec<App> = Vec::new();
    for v in file.apps {
        if let Ok(mut a) = serde_json::from_value::<App>(v) {
            a.icon = a.icon.filter(|u| icon_ok(u));
            a.data = a.data.filter(|s| data_ok(s, &a.id));
            a.data_extra.retain(|s| data_ok(s, &a.id));
            if valid(&a) && !apps.iter().any(|x| x.id == a.id) {
                apps.push(a);
            }
        }
    }
    if apps.is_empty() {
        return Err("catalogue vide".into());
    }
    Ok(apps)
}

pub fn embedded() -> Vec<App> {
    parse(EMBEDDED).expect("apps.json intégré invalide")
}

/// Copie locale (dernier catalogue réussi), sinon catalogue intégré.
pub fn offline(cache: &Path) -> Vec<App> {
    std::fs::read_to_string(cache)
        .ok()
        .and_then(|s| parse(&s).ok())
        .unwrap_or_else(embedded)
}

/// Télécharge le catalogue ; en cas de succès, garde une copie pour le mode hors-ligne.
pub fn fetch(cache: &Path) -> Result<Vec<App>, String> {
    let text = crate::net::curl(&["-fsSL", "--max-time", "20", REMOTE_URL])?;
    let apps = parse(&text)?;
    let _ = std::fs::write(cache, text);
    Ok(apps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_catalogue_integre_est_valide() {
        let apps = embedded();
        assert_eq!(apps[0].id, "spodeeze");
        assert_eq!(apps[0].asset, "Spodeeze.exe");
    }

    #[test]
    fn entrees_dangereuses_ignorees() {
        let j = r#"{"apps":[
          {"id":"ok","name":"Ok","repo":"a/b","asset":"Ok.exe"},
          {"id":"../x","name":"X","repo":"a/b","asset":"X.exe"},
          {"id":"y","name":"Y","repo":"a/b","asset":"..\\Y.exe"},
          {"id":"z","name":"Z","repo":"a/b/c","asset":"Z.exe"},
          {"id":"w","name":"W","repo":"a/b","asset":"W.zip"},
          {"id":"ok","name":"Doublon","repo":"a/b","asset":"Ok.exe"},
          {"nom":"cassée"}
        ]}"#;
        let apps = parse(j).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].name, "Ok");
        assert_eq!(apps[0].description, "");
    }

    #[test]
    fn dossiers_de_donnees_du_catalogue() {
        let apps = embedded();
        let tl = apps.iter().find(|a| a.id == "tierlist").unwrap();
        assert_eq!(tl.data.as_deref(), Some("%LOCALAPPDATA%\\com.tierlist.app"));
        assert_eq!(tl.data_extra, ["%APPDATA%\\com.tierlist.app"]);
        // un dossier étranger à l'appli est ignoré, l'appli reste
        let j = r#"{"apps":[{"id":"ok","name":"Ok","repo":"a/b","asset":"Ok.exe",
          "data":"%APPDATA%\\Microsoft","data_extra":["%APPDATA%\\Ok","%LOCALAPPDATA%\\Temp"]}]}"#;
        let a = parse(j).unwrap().remove(0);
        assert_eq!(a.data, None);
        assert_eq!(a.data_extra, ["%APPDATA%\\Ok"]);
    }

    #[test]
    fn catalogue_vide_ou_casse() {
        assert!(parse(r#"{"apps":[]}"#).is_err());
        assert!(parse("pas du json").is_err());
    }
}

/// Orange par défaut (couleur de base du launcher).
pub const DEFAULT_ACCENT: (u8, u8, u8) = (0xFF, 0x5C, 0x00);

/// « #RRGGBB » en couleur.
pub fn parse_accent(s: &str) -> Option<(u8, u8, u8)> {
    let h = s
        .trim()
        .strip_prefix('#')
        .filter(|h| h.len() == 6 && h.is_ascii())?;
    Some((
        u8::from_str_radix(&h[0..2], 16).ok()?,
        u8::from_str_radix(&h[2..4], 16).ok()?,
        u8::from_str_radix(&h[4..6], 16).ok()?,
    ))
}

/// Couleur d'une appli : orange tant qu'elle n'est pas installée ; ensuite la couleur qu'elle a
/// elle-même écrite (son réglage), sinon celle du catalogue, sinon l'orange.
pub fn pick_accent(
    installed: bool,
    from_app: Option<&str>,
    from_catalog: Option<&str>,
) -> (u8, u8, u8) {
    if !installed {
        return DEFAULT_ACCENT;
    }
    from_app
        .and_then(parse_accent)
        .or_else(|| from_catalog.and_then(parse_accent))
        .unwrap_or(DEFAULT_ACCENT)
}

#[cfg(test)]
mod tests_accent {
    use super::*;

    #[test]
    fn couleurs_d_accent() {
        assert_eq!(parse_accent("#8b5cf6"), Some((0x8b, 0x5c, 0xf6)));
        assert_eq!(parse_accent("  #8B5CF6\r\n"), Some((0x8b, 0x5c, 0xf6)));
        for bad in ["violet", "#12345", "#zzzzzz", "#éééé", "8b5cf6", ""] {
            assert_eq!(parse_accent(bad), None, "{bad}");
        }
    }

    #[test]
    fn choix_de_la_couleur() {
        let o = DEFAULT_ACCENT;
        let v = (0x8b, 0x5c, 0xf6);
        assert_eq!(
            pick_accent(false, Some("#112233"), Some("#8b5cf6")),
            o,
            "pas installée : couleur de base"
        );
        assert_eq!(
            pick_accent(true, Some("#112233"), Some("#8b5cf6")),
            (0x11, 0x22, 0x33),
            "réglage de l'appli"
        );
        assert_eq!(pick_accent(true, None, Some("#8b5cf6")), v);
        assert_eq!(pick_accent(true, Some("nawak"), Some("#8b5cf6")), v);
        assert_eq!(pick_accent(true, None, None), o);
    }
}

fn luminance((r, g, b): (u8, u8, u8)) -> f32 {
    let f = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
}

/// Rend une couleur d'appli utilisable : trop sombre, on l'éclaircit (sinon elle disparaît sur le
/// fond noir) ; renvoie aussi la couleur du texte posé dessus (blanc, ou noir si l'accent est clair).
pub fn readable(rgb: (u8, u8, u8)) -> ((u8, u8, u8), (u8, u8, u8)) {
    let mut c = rgb;
    while luminance(c) < 0.06 {
        let up = |v: u8| v + ((255 - v) as f32 * 0.2).ceil() as u8;
        c = (up(c.0), up(c.1), up(c.2));
    }
    let contrast_white = 1.05 / (luminance(c) + 0.05);
    let contrast_black = (luminance(c) + 0.05) / 0.05;
    (
        c,
        if contrast_white >= 3.0 || contrast_white >= contrast_black {
            (255, 255, 255)
        } else {
            (0, 0, 0)
        },
    )
}

#[cfg(test)]
mod tests_lisibilite {
    use super::*;

    #[test]
    fn couleurs_extremes() {
        let (c, t) = readable((0, 0, 0));
        assert!(luminance(c) >= 0.06, "{c:?}");
        assert_eq!(t, (255, 255, 255));
        assert_eq!(readable((255, 255, 255)).1, (0, 0, 0));
        assert_eq!(readable((255, 255, 0)).1, (0, 0, 0));
        assert_eq!(readable(DEFAULT_ACCENT), (DEFAULT_ACCENT, (255, 255, 255)));
        assert_eq!(readable((0x8b, 0x5c, 0xf6)).1, (255, 255, 255));
    }
}

#[cfg(test)]
mod tests_icon {
    use super::*;

    #[test]
    fn logos_acceptes_ou_ignores() {
        let j = |icon: &str| {
            format!(
                r#"{{"apps":[{{"id":"a","name":"A","repo":"o/n","asset":"A.exe","icon":"{icon}"}}]}}"#
            )
        };
        let ok = "https://raw.githubusercontent.com/o/n/main/i.png";
        assert_eq!(parse(&j(ok)).unwrap()[0].icon.as_deref(), Some(ok));
        for bad in [
            "http://raw.githubusercontent.com/o/n/i.png",
            "https://evil.example/i.png",
            "file:///C:/x.png",
            "https://github.com/o/n/a b.png",
        ] {
            // l'appli reste, seul le logo est ignoré
            assert_eq!(parse(&j(bad)).unwrap()[0].icon, None, "{bad}");
        }
    }
}
