# Publier une mise à jour de Factur-X Reader

La [vérification des versions](../README.md#mises-à-jour) fonctionne sans clé de signature.
Pour installer les mises à jour depuis l’application, la version installée doit déjà contenir
la clé publique qui correspond à la signature de la nouvelle version. **La première version
équipée de cette clé s’installe donc manuellement.**

## Préparer la signature une seule fois

1. Utiliser la paire de clés Tauri du projet si elle existe. Pour la première configuration,
   lancer les commandes suivantes depuis le dépôt et choisir un mot de passe.

   ```sh
   npm ci
   mkdir -p "$HOME/.tauri"
   npm run tauri -- signer generate -w "$HOME/.tauri/facturx-reader.key"
   ```

2. Conserver la clé privée et son mot de passe hors du dépôt avec une sauvegarde sécurisée.
   Une nouvelle paire ne permettra pas aux applications déjà installées de vérifier les mises
   à jour signées avec cette nouvelle clé.
3. Dans **Settings → Secrets and variables → Actions** du dépôt GitHub, renseigner les valeurs
   ci-dessous. Copier le contenu complet de chaque fichier, sans le décoder.

| Nom | Type GitHub | Valeur |
|---|---|---|
| `TAURI_SIGNING_PUBLIC_KEY` | Variable | Contenu de `facturx-reader.key.pub` |
| `TAURI_SIGNING_PRIVATE_KEY` | Secret | Contenu de `facturx-reader.key` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Secret | Mot de passe de la clé privée |

La [signature des mises à jour Tauri](https://v2.tauri.app/plugin/updater/#signing-updates)
authentifie les paquets téléchargés par l’application. La signature de code Windows et la
notarisation Apple sont des démarches distinctes.

## Préparer et contrôler une publication

1. Aligner la version de `src-tauri/tauri.conf.json`, de Cargo et de npm. Déclencher le
   [workflow Release](../.github/workflows/release.yml) sur le tag correspondant `vX.Y.Z`.
   Sans clés, le workflow conserve les installeurs manuels. Si une seule des deux clés est
   configurée, il s’arrête.
2. Attendre la fin des trois compilations et de **verify-updater**. Avec les clés configurées,
   les paquets, leurs signatures et `latest.json` sont joints au brouillon GitHub. Le contrôle
   vérifie la version, les liens vers les paquets et l’identifiant de la clé pour Windows
   (MSI et NSIS), macOS (application universelle Intel et Apple Silicon) et Linux (AppImage,
   DEB et RPM). Ne pas renommer ou remplacer les fichiers après ce contrôle.
3. Relire les notes et publier le brouillon. Une version `v0.x.y` conserve le statut **Pre-release**.
   Le client compare les numéros des 30 publications récentes et ignore les brouillons, les
   suffixes tels que `-rc.1` et les préversions à partir de `1.0.0`.
4. Sur une installation de test de la version précédente, ouvrir **Aide → Mises à jour…**,
   vérifier le numéro proposé, confirmer l’installation, puis contrôler la version au
   redémarrage et la reprise de la session. Répéter pour chaque format distribué.

Le client refuse les paquets absents de la publication sélectionnée et les versions plus
anciennes ou identiques. La signature doit couvrir le numéro annoncé (`requireSignedVersion`).
En cas d’erreur, la page GitHub reste accessible pour une installation manuelle.
