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
  "repo": "wofime/monappli",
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
