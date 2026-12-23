# Launcher

Un seul programme à donner : **`Launcher.exe`**. Il affiche la liste de mes applications et propose, pour chacune, **Installer**, **Mettre à jour** ou **Lancer**. Il se met aussi à jour tout seul.

- Les applications s'installent dans `%LOCALAPPDATA%\Launcher\apps\<id>\` (leurs données restent là où elles étaient).
- Les versions installées sont notées dans `%LOCALAPPDATA%\Launcher\installed.json`.
- Sans Internet, le launcher reste utilisable : il lance ce qui est déjà installé.
- Rien n'est envoyé nulle part : seuls des fichiers publics de GitHub sont lus (via `curl.exe`, fourni avec Windows).

## Ajouter une application

Pas besoin de recompiler : il suffit d'ajouter une entrée dans [`apps.json`](apps.json) et de la publier sur la branche `main`. Le launcher relit ce fichier à chaque ouverture.

```json
{
  "id": "monappli",
  "name": "Mon appli",
  "description": "Une phrase courte.",
  "repo": "Kymoa/monappli",
  "asset": "MonAppli.exe"
}
```

- `id` : minuscules, chiffres, `-` ou `_` (nom du dossier d'installation).
- `repo` : dépôt GitHub public `proprietaire/nom`.
- `asset` : nom **exact** du `.exe` joint à chaque version.
- `accent` (facultatif) : couleur de l'appli, `#RRGGBB` (orange par défaut).

Le dépôt de l'application doit publier ses versions sur des étiquettes `vX.Y.Z` avec cet `.exe` en pièce jointe (voir `.github/workflows/release.yml` comme modèle).

## Publier une version du launcher

1. Changer `version` dans `Cargo.toml` (ex. `0.2.0`) et lancer `cargo build` pour mettre `Cargo.lock` à jour.
2. Commit, puis :

```powershell
git tag v0.2.0
git push origin main v0.2.0
```

GitHub Actions compile et publie `Launcher.exe` (jamais depuis le PC : l'exe local contiendrait des chemins personnels).

## Développement

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo test -- --ignored   # essais réels avec le réseau (télécharge Spodeeze)
```

`LAUNCHER_HOME` remplace le dossier `%LOCALAPPDATA%\Launcher` (pratique pour les essais).

## Couleur des applications

- Tant qu'une appli n'est pas installée, sa carte est **orange** (couleur de base du launcher).
- Une fois installée, la carte prend la couleur de l'appli : celle qu'elle a écrite elle-même, sinon le champ `accent` du catalogue, sinon l'orange.
- Pour que le launcher suive la couleur choisie dans une appli, **l'appli écrit** `#RRGGBB` (sans rien d'autre) dans `%LOCALAPPDATA%\Launcher\accents\<id>.txt`, au démarrage et à chaque changement de couleur (seulement si le dossier `%LOCALAPPDATA%\Launcher` existe ; écrire dans un fichier temporaire puis renommer). Le launcher relit ce fichier toutes les 2 secondes.
- Les couleurs trop sombres sont éclaircies et le texte des boutons devient noir sur les couleurs claires.

## Fenêtre

Le contenu grandit avec la fenêtre (jusqu'à ×1,8 en plein écran) et se centre verticalement.

## Versions installées

Le launcher lit la version inscrite dans le `.exe` de chaque appli (champ « Version du fichier »). Si une appli s'est mise à jour seule, le launcher le sait. Les applis doivent donc avoir leur version dans l'exe (`winresource` le fait depuis `Cargo.toml`).

## Premier lancement sous Windows

`Launcher.exe` n'est pas signé : après un téléchargement par navigateur, Windows peut afficher « Windows a protégé votre ordinateur ». Il faut cliquer sur « Informations complémentaires » puis « Exécuter quand même ». Les applis téléchargées ensuite par le launcher n'ont pas cette alerte.

## Paramètres

Le bouton **PARAMÈTRES** (tout en bas de la colonne de gauche) ouvre :

- **Mises à jour** : vérifier maintenant, et mettre à jour le launcher quand une nouvelle version existe (un point orange le signale sur le bouton).
- **Dossier d'installation** : choisir où les applications se téléchargent (réglage enregistré dans `%LOCALAPPDATA%\Launcher\settings.json`). Les applications déjà installées ailleurs ne sont pas déplacées : le launcher les voit comme « pas installées » tant qu'elles ne sont pas dans le nouveau dossier.
- **Affichage** : plein écran. **F11** l'active et le quitte, **Échap** le quitte aussi.

## Logos

- **Le launcher** : `assets/launcher.ico` (icône du .exe et du raccourci) et `assets/launcher.png` (fenêtre et en-tête). Un « L » en blocs sur un bouton orange à tranche épaisse, comme les boutons de l'interface.
- **Une appli** : ajouter `"icon": "https://raw.githubusercontent.com/..."` (PNG, 2 Mo au plus, adresse https de GitHub seulement) dans `apps.json`. Le launcher le télécharge une fois (dossier `%LOCALAPPDATA%\Launcher\icons`), le rafraîchit chaque semaine et l'affiche dans la colonne et sur la vitrine. Sans `icon`, ou hors ligne la première fois, c'est la lettre de l'appli sur sa couleur.

## Réglages ajoutés en 0.2.0

- **Taille de l'interface** (Auto, 100, 125, 150 %), **démarrer en plein écran**, **retenir la taille et la position de la fenêtre**, **réduire les animations** (sans halo, bouton immobile, barre de progression fixe).
- **Après « Lancer »** : le launcher reste ouvert, se réduit ou se ferme.
- **Désinstaller** une appli (section « Applications »). Seul le `.exe` est supprimé. Si l'appli déclare un dossier de données dans `apps.json` (`"data": "%APPDATA%\\Nom"` ou `"%LOCALAPPDATA%\\Nom"`, un seul nom de dossier, qui porte le nom de l'appli : `id` en entier ou entre deux points, comme `com.tierlist.app`), un second bouton rouge propose de le supprimer aussi (définitif). D'autres dossiers peuvent être ajoutés dans `"data_extra": ["…"]` (ignoré jusqu'à la 0.2.4). Si les données résistent, l'appli reste installée pour pouvoir réessayer. Refusé si l'appli est ouverte.
- **Réinitialiser les réglages** : remet les réglages à zéro, sans toucher aux applis ni au dossier d'installation.
- Les réglages sont dans `%LOCALAPPDATA%\Launcher\settings.json`. Un ancien fichier reste lisible (les champs absents prennent leur valeur par défaut).
