//! Seules les commandes de ce module accèdent aux publications GitHub.
//! L'interface ne fournit ni URL, ni signature, ni chemin d'installation.

use std::time::Duration;

use semver::Version;
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{async_runtime::Mutex, utils::platform::bundle_type, AppHandle, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

const API: &str = "https://api.github.com/repos/simongrossi/FacturX-Reader/releases";
const RELEASES: &str = "https://github.com/simongrossi/FacturX-Reader/releases";
const CHECK_TIMEOUT: Duration = Duration::from_secs(12);
const BUSY: &str = "Une vérification ou une installation est déjà en cours.";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    id: u64,
    name: String,
    size: u64,
}

// Le workflow publie les v0.x.y comme préversions. /latest les exclut et
// l'ordre de publication ne correspond pas toujours à l'ordre des versions.
fn newest(releases: Vec<Release>, current: &Version) -> Option<Release> {
    releases
        .into_iter()
        .filter_map(|release| {
            let v = Version::parse(release.tag_name.strip_prefix('v')?).ok()?;
            if release.draft
                || !v.pre.is_empty()
                || !v.build.is_empty()
                || (release.prerelease && v.major != 0)
                || !v.cmp_precedence(current).is_gt()
            {
                return None;
            }
            Some((v, release))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, release)| release)
}

async fn releases() -> Result<Vec<Release>, String> {
    let response = reqwest::Client::builder()
        .https_only(true)
        .user_agent("FacturX-Reader")
        .timeout(CHECK_TIMEOUT)
        .build()
        .map_err(|_| "Impossible d’initialiser la connexion à GitHub.")?
        .get(format!("{API}?per_page=30"))
        .send()
        .await
        .map_err(|_| "GitHub est inaccessible. Vérifiez votre connexion et réessayez.")?;
    if !response.status().is_success() {
        return Err(format!(
            "GitHub a répondu HTTP {}. Réessayez plus tard.",
            response.status()
        ));
    }
    response
        .json()
        .await
        .map_err(|_| "Réponse de GitHub illisible.".into())
}

// tauri-action v1 inscrit dans latest.json l'URL du paquet dans l'API GitHub.
// Refuser un paquet externe, d'une autre publication ou d'un autre format.
fn matches_asset(assets: &[Asset], url: &str, bundle: &str) -> bool {
    let suffix = match bundle {
        "app" => ".app.tar.gz",
        "appimage" => ".AppImage",
        "msi" => ".msi",
        "nsis" => "-setup.exe",
        "deb" => ".deb",
        "rpm" => ".rpm",
        _ => return false,
    };
    assets.iter().any(|a| {
        a.name.ends_with(suffix)
            && (1..=256 * 1024 * 1024).contains(&a.size)
            && url == format!("{API}/assets/{}", a.id)
    })
}

// Sur macOS, Tauri indique le type « app » même pour un binaire lancé
// directement. Ne jamais laisser le plugin remplacer son dossier parent.
#[cfg(any(target_os = "macos", test))]
fn in_macos_bundle(exe: &std::path::Path) -> bool {
    let Some(dir) = exe.parent() else {
        return false;
    };
    dir.ends_with("Contents/MacOS")
        && dir
            .ancestors()
            .nth(2)
            .and_then(|p| p.extension())
            .is_some_and(|ext| ext == "app")
}

async fn installer(app: &AppHandle, release: &Release) -> Option<Update> {
    if !app.config().plugins.0.contains_key("updater")
        || !release
            .assets
            .iter()
            .any(|a| a.name == "latest.json" && a.size <= 1024 * 1024)
    {
        return None;
    }
    let bundle = bundle_type()?.to_string();
    #[cfg(target_os = "macos")]
    if !in_macos_bundle(&tauri::utils::platform::current_exe().ok()?) {
        return None;
    }
    #[cfg(target_os = "linux")]
    if bundle == "appimage" && app.env().appimage.is_none() {
        return None;
    }
    let target = format!("{}-{bundle}", tauri_plugin_updater::target()?);
    let endpoint = format!("{RELEASES}/download/{}/latest.json", release.tag_name);
    let mut update = app
        .updater_builder()
        .target(target)
        .endpoints(vec![endpoint.parse().ok()?])
        .ok()?
        .configure_client(|c| c.https_only(true))
        .timeout(CHECK_TIMEOUT)
        .build()
        .ok()?
        .check()
        .await
        .ok()??;
    if update.version != release.tag_name[1..]
        || update.signature.trim().is_empty()
        || !matches_asset(&release.assets, update.download_url.as_str(), &bundle)
    {
        return None;
    }
    update.timeout = Some(Duration::from_secs(300));
    Some(update)
}

pub struct Offer {
    tag: String,
    installer: Option<Update>,
}

type Pending = Mutex<Option<Offer>>;

pub fn setup(app: &tauri::App) -> tauri::Result<()> {
    // Seules les distributions configurées avec la clé publique embarquent
    // le plugin actif. Les autres peuvent toujours signaler les nouveautés.
    if app.config().plugins.0.contains_key("updater") {
        app.handle()
            .plugin(tauri_plugin_updater::Builder::new().build())?;
    }
    app.manage(Pending::default());
    Ok(())
}

#[tauri::command]
pub async fn check_update(app: AppHandle, pending: State<'_, Pending>) -> Result<Value, String> {
    let mut pending = pending.try_lock().map_err(|_| BUSY)?;
    let Some(release) = newest(releases().await?, &app.package_info().version) else {
        *pending = None;
        return Ok(Value::Null);
    };
    let installer = installer(&app, &release).await;
    let result = json!({
        "version": &release.tag_name[1..],
        "prerelease": release.prerelease,
        "installable": installer.is_some(),
    });
    *pending = Some(Offer {
        tag: release.tag_name,
        installer,
    });
    Ok(result)
}

#[tauri::command]
pub async fn open_releases(pending: State<'_, Pending>) -> Result<(), String> {
    let url = match pending.try_lock().as_deref() {
        Ok(Some(offer)) => format!("{RELEASES}/tag/{}", offer.tag),
        _ => RELEASES.to_owned(),
    };
    open::that_detached(url).map_err(|_| format!("Ouvrez {RELEASES} dans votre navigateur."))
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    pending: State<'_, Pending>,
    version: String,
    progress: tauri::ipc::Channel<u8>,
) -> Result<(), String> {
    let mut pending = pending.try_lock().map_err(|_| BUSY)?;
    let update = pending
        .as_ref()
        .and_then(|offer| offer.installer.as_ref())
        .filter(|update| update.version == version)
        .ok_or("Cette mise à jour n’est plus disponible. Relancez la vérification.")?;

    // Tauri vérifie la signature et la version signée avant toute installation.
    // Sous Windows, l'installeur prend en charge le redémarrage.
    let mut downloaded = 0u64;
    let mut last_percent = 0;
    update
        .download_and_install(
            |chunk, total| {
                downloaded += chunk as u64;
                if let Some(size) = total.filter(|n| *n > 0) {
                    let percent = (downloaded * 100 / size).min(99) as u8;
                    if percent > last_percent {
                        last_percent = percent;
                        let _ = progress.send(percent);
                    }
                }
            },
            || {
                let _ = progress.send(100);
            },
        )
        .await
        .map_err(|error| {
            use tauri_plugin_updater::Error::*;
            match error {
                Minisign(_)
                | Base64(_)
                | SignatureUtf8(_)
                | SignedVersionMismatch { .. }
                | MissingSignedVersion => {
                    "Signature ou version du paquet invalide. Installation refusée."
                }
                Reqwest(_) | Network(_) => {
                    "Téléchargement impossible. Vérifiez votre connexion et réessayez."
                }
                _ => "Installation impossible. Téléchargez la mise à jour depuis GitHub.",
            }
        })?;
    *pending = None;
    app.request_restart();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, prerelease: bool) -> Release {
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease,
            assets: vec![],
        }
    }

    #[test]
    fn preversions_du_projet_par_ordre_semantique() {
        let releases = vec![
            release("v0.9.9", true),
            release("v0.11.0", true),
            release("v0.10.1", true),
        ];
        let latest = newest(releases, &Version::new(0, 9, 0)).unwrap();
        assert_eq!(latest.tag_name, "v0.11.0");
        assert!(latest.prerelease);
        let stable = release("v1.0.0", false);
        assert_eq!(
            newest(vec![latest, stable], &Version::new(0, 10, 0))
                .unwrap()
                .tag_name,
            "v1.0.0"
        );
    }

    #[test]
    fn exclut_brouillons_candidats_tags_invalides_et_retours_en_arriere() {
        let releases = vec![
            Release {
                draft: true,
                ..release("v0.14.0", true)
            },
            release("v0.10.0", true),
            release("v0.11.0", true),
            release("v0.12.0-rc.1", true),
            release("v0.12.0+build", false),
            release("v0.13.0/notes", false),
            release("v1.0.0", true),
            release("main", false),
        ];
        assert!(newest(releases, &Version::new(0, 11, 0)).is_none());
    }

    #[test]
    fn exige_le_paquet_de_la_publication_et_du_bon_format() {
        for (bundle, suffix) in [
            ("app", "_universal.app.tar.gz"),
            ("appimage", "_amd64.AppImage"),
            ("deb", "_amd64.deb"),
            ("rpm", ".x86_64.rpm"),
            ("nsis", "_x64-setup.exe"),
            ("msi", "_x64_en-US.msi"),
        ] {
            let assets = [Asset {
                id: 21,
                name: format!("Factur-X.Reader{suffix}"),
                size: 4000,
            }];
            let url = format!("{API}/assets/21");
            assert!(matches_asset(&assets, &url, bundle));
            assert!(!matches_asset(&assets, &format!("{API}/assets/22"), bundle));
            assert!(!matches_asset(
                &assets,
                "https://example.com/assets/21",
                bundle
            ));
            assert!(!matches_asset(
                &assets,
                &url.replace("https:", "http:"),
                bundle
            ));
            assert!(!matches_asset(
                &assets,
                &url,
                if bundle == "app" { "rpm" } else { "app" }
            ));
        }
    }

    #[test]
    fn ne_remplace_pas_un_dossier_de_developpement() {
        use std::path::Path;
        assert!(in_macos_bundle(Path::new(
            "/Applications/Factur-X Reader.app/Contents/MacOS/facturx-reader"
        )));
        assert!(!in_macos_bundle(Path::new("target/release/facturx-reader")));
        assert!(!in_macos_bundle(Path::new(
            "projet/Contents/MacOS/facturx-reader"
        )));
    }
}
