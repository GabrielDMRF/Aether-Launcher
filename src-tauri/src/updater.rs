use serde::{Deserialize, Serialize};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{RemoteRelease, UpdaterExt};
use url::Url;

const REPOSITORY: &str = "GabrielDMRF/Aether-Launcher";
const STABLE_ENDPOINT: &str =
    "https://github.com/GabrielDMRF/Aether-Launcher/releases/latest/download/latest.json";
const BETA_ENDPOINT: &str =
    "https://github.com/GabrielDMRF/Aether-Launcher/releases/download/beta/latest.json";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherUpdate {
    pub version: String,
    pub current_version: String,
    pub notes: Option<String>,
    pub published_at: Option<String>,
    pub critical: bool,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
    prerelease: bool,
    draft: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherRelease {
    pub tag_name: String,
    pub name: String,
    pub body: String,
    pub published_at: Option<String>,
    pub url: String,
    pub prerelease: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadProgress {
    downloaded: u64,
    total: Option<u64>,
}

fn endpoint_for(channel: &str) -> Result<&'static str, String> {
    match channel {
        "stable" => Ok(STABLE_ENDPOINT),
        "beta" => Ok(BETA_ENDPOINT),
        _ => Err("El canal de actualización debe ser stable o beta.".into()),
    }
}

fn updater_for(app: &AppHandle, channel: &str) -> Result<tauri_plugin_updater::Updater, String> {
    let endpoint = endpoint_for(channel)?;
    let url = Url::parse(endpoint).map_err(|error| {
        format!("La dirección del canal de actualización no es válida: {error}")
    })?;
    let allow_downgrade = channel == "stable";

    app.updater_builder()
        .endpoints(vec![url])
        .map_err(|error| format!("No se pudo configurar el canal de actualización: {error}"))?
        .version_comparator(move |current, remote: RemoteRelease| {
            if allow_downgrade {
                remote.version != current
            } else {
                remote.version > current
            }
        })
        .build()
        .map_err(|error| format!("No se pudo iniciar el actualizador: {error}"))
}

#[tauri::command]
pub async fn check_launcher_update(
    app: AppHandle,
    channel: String,
) -> Result<Option<LauncherUpdate>, String> {
    let updater = updater_for(&app, &channel)?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|error| format!("No se pudo consultar el canal {channel}: {error}"))?
    else {
        return Ok(None);
    };

    let notes = update.body;
    let critical = notes
        .as_deref()
        .map(|body| body.trim_start().starts_with("[CRITICAL]"))
        .unwrap_or(false);

    Ok(Some(LauncherUpdate {
        version: update.version,
        current_version: update.current_version,
        notes,
        published_at: update.date.map(|date| date.to_string()),
        critical,
    }))
}

#[tauri::command]
pub async fn install_launcher_update(
    app: AppHandle,
    channel: String,
    version: String,
) -> Result<(), String> {
    let updater = updater_for(&app, &channel)?;
    let update = updater
        .check()
        .await
        .map_err(|error| format!("No se pudo verificar la actualización: {error}"))?
        .ok_or_else(|| "La actualización ya no está disponible en este canal.".to_string())?;

    if update.version != version {
        return Err("La versión disponible cambió. Vuelve a comprobar las actualizaciones.".into());
    }

    let app_for_progress = app.clone();
    let app_for_finish = app.clone();
    let mut downloaded = 0_u64;
    update
        .download_and_install(
            move |chunk_length, content_length| {
                downloaded += chunk_length as u64;
                if let Err(error) = app_for_progress.emit(
                    "launcher-update-progress",
                    DownloadProgress {
                        downloaded,
                        total: content_length,
                    },
                ) {
                    eprintln!("No se pudo emitir el progreso de actualización: {error}");
                }
            },
            move || {
                if let Err(error) = app_for_finish.emit("launcher-update-download-finished", ()) {
                    eprintln!("No se pudo emitir el fin de descarga: {error}");
                }
            },
        )
        .await
        .map_err(|error| {
            format!("La actualización no se instaló. La aplicación y las instancias siguen intactas: {error}")
        })?;

    #[cfg(not(target_os = "windows"))]
    app.emit("launcher-update-installed", ()).map_err(|error| {
        format!("La actualización se instaló, pero no se pudo notificar el reinicio: {error}")
    })?;
    Ok(())
}

#[tauri::command]
pub async fn list_launcher_releases(channel: String) -> Result<Vec<LauncherRelease>, String> {
    if channel != "stable" && channel != "beta" {
        return Err("El canal de actualización debe ser stable o beta.".into());
    }

    let client = reqwest::Client::builder()
        .user_agent("Aether-Launcher")
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|error| format!("No se pudo preparar la consulta de versiones: {error}"))?;
    let response = client
        .get(format!(
            "https://api.github.com/repos/{REPOSITORY}/releases?per_page=30"
        ))
        .send()
        .await
        .map_err(|error| format!("No se pudo cargar el historial de versiones: {error}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "GitHub respondió con HTTP {} al cargar el historial de versiones.",
            response.status()
        ));
    }

    let releases = response
        .json::<Vec<GitHubRelease>>()
        .await
        .map_err(|error| format!("El historial de versiones de GitHub no es válido: {error}"))?;

    Ok(releases
        .into_iter()
        .filter(|release| {
            !release.draft
                && release.tag_name != "beta"
                && release.prerelease == (channel == "beta")
        })
        .map(|release| LauncherRelease {
            tag_name: release.tag_name.clone(),
            name: release.name.unwrap_or(release.tag_name),
            body: release.body.unwrap_or_default(),
            published_at: release.published_at,
            url: release.html_url,
            prerelease: release.prerelease,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::endpoint_for;

    #[test]
    fn only_known_update_channels_are_accepted() {
        assert!(endpoint_for("stable").is_ok());
        assert!(endpoint_for("beta").is_ok());
        assert!(endpoint_for("nightly").is_err());
    }
}
