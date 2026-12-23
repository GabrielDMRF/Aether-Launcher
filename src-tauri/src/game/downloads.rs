use futures_util::{stream, StreamExt};
use reqwest::{Client, StatusCode};
use serde::Serialize;
use sha1::{Digest, Sha1};
use std::{
    collections::HashSet,
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tauri::Emitter;
use tokio::{
    fs::{self, OpenOptions},
    io::AsyncWriteExt,
    sync::Semaphore,
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    pub version: String,
    pub completed: u64,
    pub total: u64,
    pub current_file: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bytes_per_second: u64,
    pub eta_seconds: Option<u64>,
}

pub(super) struct DownloadItem {
    pub url: String,
    pub destination: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub label: String,
}

pub(super) async fn download_many(
    app: &tauri::AppHandle,
    version: &str,
    mut items: Vec<DownloadItem>,
) -> Result<(), String> {
    let mut destinations = HashSet::new();
    items.retain(|item| destinations.insert(item.destination.clone()));
    let total = items.len() as u64;
    let total_bytes = items
        .iter()
        .filter_map(|item| item.size)
        .fold(0_u64, u64::saturating_add);
    let started_at = Instant::now();
    app.emit(
        "install-progress",
        InstallProgress {
            version: version.to_owned(),
            completed: 0,
            total,
            current_file: "Preparando descargas".into(),
            downloaded_bytes: 0,
            total_bytes,
            speed_bytes_per_second: 0,
            eta_seconds: None,
        },
    )
    .map_err(|error| format!("No se pudo actualizar el progreso: {error}"))?;

    let client = Client::builder()
        .user_agent(concat!("AetherLauncher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(20))
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|error| format!("No se pudo inicializar el cliente HTTP: {error}"))?;
    let semaphore = Arc::new(Semaphore::new(8));
    let completed = Arc::new(AtomicU64::new(0));
    let downloaded_bytes = Arc::new(AtomicU64::new(0));
    let network_bytes = Arc::new(AtomicU64::new(0));
    let last_emitted = Arc::new(tokio::sync::Mutex::new(Instant::now()));
    let mut tasks = stream::iter(items)
        .map(|item| {
            let client = client.clone();
            let semaphore = Arc::clone(&semaphore);
            let completed = Arc::clone(&completed);
            let downloaded_bytes = Arc::clone(&downloaded_bytes);
            let network_bytes = Arc::clone(&network_bytes);
            let last_emitted = Arc::clone(&last_emitted);
            let app = app.clone();
            let version = version.to_owned();
            async move {
                let _permit = semaphore
                    .acquire_owned()
                    .await
                    .map_err(|error| format!("No se pudo iniciar una descarga: {error}"))?;
                let label = item.label.clone();
                let (bytes, transferred) = download_one(&client, item).await?;
                let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                let downloaded = downloaded_bytes.fetch_add(bytes, Ordering::Relaxed) + bytes;
                let network_total =
                    network_bytes.fetch_add(transferred, Ordering::Relaxed) + transferred;
                let mut last_time = last_emitted.lock().await;
                let now = Instant::now();
                if done == total || now.duration_since(*last_time) >= Duration::from_millis(150) {
                    *last_time = now;
                    let elapsed = started_at.elapsed().as_secs_f64().max(0.001);
                    let speed = (network_total as f64 / elapsed) as u64;
                    let remaining = total_bytes.saturating_sub(downloaded);
                    app.emit(
                        "install-progress",
                        InstallProgress {
                            version,
                            completed: done,
                            total,
                            current_file: label,
                            downloaded_bytes: downloaded,
                            total_bytes,
                            speed_bytes_per_second: speed,
                            eta_seconds: if remaining == 0 {
                                Some(0)
                            } else if speed > 0 {
                                Some(remaining / speed)
                            } else {
                                None
                            },
                        },
                    )
                    .map_err(|error| format!("No se pudo actualizar el progreso: {error}"))?;
                }
                Ok::<(), String>(())
            }
        })
        .buffer_unordered(8);

    while let Some(result) = tasks.next().await {
        result?;
    }
    Ok(())
}

pub(super) async fn download_bytes(
    client: &Client,
    url: &str,
    expected_sha1: Option<&str>,
) -> Result<Vec<u8>, String> {
    require_https(url)?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Error de red descargando metadatos: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "El servidor devolvió HTTP {} al descargar metadatos.",
            response.status().as_u16()
        ));
    }
    if response.url().scheme() != "https" {
        return Err("Se rechazó una redirección no segura al descargar metadatos.".into());
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("No se pudieron leer los metadatos: {error}"))?;
    if let Some(expected) = expected_sha1 {
        validate_sha1(expected)?;
        let actual = sha1_bytes(&bytes);
        if !actual.eq_ignore_ascii_case(expected) {
            return Err("El hash SHA-1 de los metadatos no coincide con Mojang.".into());
        }
    }
    Ok(bytes.to_vec())
}

pub(super) async fn sha1_file(path: &Path) -> Result<String, String> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        let mut file = File::open(&path)
            .map_err(|error| format!("No se pudo abrir {}: {error}", path.display()))?;
        let mut hasher = Sha1::new();
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let read = file
                .read(&mut buffer)
                .map_err(|error| format!("No se pudo verificar {}: {error}", path.display()))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        Ok(format!("{:x}", hasher.finalize()))
    })
    .await
    .map_err(|error| format!("Falló la tarea de verificación SHA-1: {error}"))?
}

pub(super) fn sha1_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha1::digest(bytes))
}

pub(super) fn safe_relative_path(value: &str) -> Result<PathBuf, String> {
    let path = Path::new(value);
    if value.is_empty()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(format!(
            "Se rechazó una ruta de instalación no segura: {value}"
        ));
    }
    Ok(path.to_owned())
}

async fn download_one(client: &Client, item: DownloadItem) -> Result<(u64, u64), String> {
    require_https(&item.url)?;
    if let Some(expected) = item.sha1.as_deref() {
        validate_sha1(expected)?;
    }
    if let Some(parent) = item.destination.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("No se pudo crear {}: {error}", parent.display()))?;
    }

    if verify_existing(&item).await? {
        let size = fs::metadata(&item.destination)
            .await
            .map(|metadata| metadata.len())
            .map_err(|error| format!("No se pudo leer el tamaño de {}: {error}", item.label));
        return size.map(|size| (size, 0));
    }
    let part_path = item.destination.with_extension("part");
    let mut last_error = "La descarga no se completó.".to_owned();
    let mut transferred = 0_u64;
    for attempt in 1..=3 {
        match download_attempt(client, &item, &part_path).await {
            Ok(bytes_received) => {
                transferred = transferred.saturating_add(bytes_received);
                if let Some(size) = item.size {
                    let metadata = fs::metadata(&part_path).await.map_err(|error| {
                        format!("No se pudo verificar el tamaño descargado: {error}")
                    })?;
                    if metadata.len() != size {
                        last_error = format!(
                            "Tamaño incorrecto para {}: se esperaban {size} bytes y llegaron {}.",
                            item.label,
                            metadata.len()
                        );
                        if metadata.len() > size {
                            let _ = fs::remove_file(&part_path).await;
                        }
                        if attempt < 3 {
                            continue;
                        }
                        break;
                    }
                }
                if let Some(expected) = item.sha1.as_deref() {
                    let actual = sha1_file(&part_path).await?;
                    if !actual.eq_ignore_ascii_case(expected) {
                        let _ = fs::remove_file(&part_path).await;
                        last_error = format!("El hash SHA-1 de {} no coincide.", item.label);
                        if attempt < 3 {
                            continue;
                        }
                        break;
                    }
                }
                let downloaded_size = fs::metadata(&part_path)
                    .await
                    .map_err(|error| format!("No se pudo finalizar {}: {error}", item.label))?
                    .len();
                if item.destination.exists() {
                    fs::remove_file(&item.destination).await.map_err(|error| {
                        format!(
                            "No se pudo reemplazar {}: {error}",
                            item.destination.display()
                        )
                    })?;
                }
                fs::rename(&part_path, &item.destination)
                    .await
                    .map_err(|error| format!("No se pudo instalar {}: {error}", item.label))?;
                return Ok((downloaded_size, transferred));
            }
            Err(error) => {
                last_error = error;
                if attempt < 3 {
                    tokio::time::sleep(std::time::Duration::from_millis(300 * attempt)).await;
                }
            }
        }
    }
    Err(last_error)
}

async fn verify_existing(item: &DownloadItem) -> Result<bool, String> {
    let metadata = match fs::metadata(&item.destination).await {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => {
            return Err(format!(
                "No se pudo revisar {}: {error}",
                item.destination.display()
            ))
        }
    };
    if item.size.map_or(false, |size| metadata.len() != size) {
        fs::remove_file(&item.destination)
            .await
            .map_err(|error| format!("No se pudo borrar el archivo incompleto: {error}"))?;
        return Ok(false);
    }
    if let Some(expected) = item.sha1.as_deref() {
        let actual = sha1_file(&item.destination).await?;
        if !actual.eq_ignore_ascii_case(expected) {
            fs::remove_file(&item.destination).await.map_err(|error| {
                format!("No se pudo borrar el archivo con hash incorrecto: {error}")
            })?;
            return Ok(false);
        }
    }
    Ok(true)
}

async fn download_attempt(
    client: &Client,
    item: &DownloadItem,
    part_path: &Path,
) -> Result<u64, String> {
    let offset = fs::metadata(part_path)
        .await
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    let mut request = client.get(&item.url);
    if offset > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={offset}-"));
    }
    let response = request
        .send()
        .await
        .map_err(|error| format!("Error de red descargando {}: {error}", item.label))?;
    if response.status() == StatusCode::RANGE_NOT_SATISFIABLE && offset > 0 {
        if let Some(expected) = item.sha1.as_deref() {
            if sha1_file(part_path).await?.eq_ignore_ascii_case(expected) {
                return Ok(0);
            }
        }
        fs::remove_file(part_path)
            .await
            .map_err(|error| format!("No se pudo reiniciar {}: {error}", item.label))?;
        return Err("El servidor rechazó reanudar; se reiniciará la descarga.".into());
    }
    if !response.status().is_success() {
        return Err(format!(
            "El servidor respondió HTTP {} al descargar {}.",
            response.status().as_u16(),
            item.label
        ));
    }
    if response.url().scheme() != "https" {
        return Err("Se rechazó una redirección no segura en una descarga.".into());
    }
    let append = offset > 0 && response.status() == StatusCode::PARTIAL_CONTENT;
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append)
        .open(part_path)
        .await
        .map_err(|error| format!("No se pudo abrir la descarga temporal: {error}"))?;
    let mut body = response.bytes_stream();
    let mut bytes_received = 0_u64;
    while let Some(chunk) = body.next().await {
        let chunk = chunk
            .map_err(|error| format!("Se interrumpió la descarga de {}: {error}", item.label))?;
        file.write_all(&chunk)
            .await
            .map_err(|error| format!("No se pudo guardar {}: {error}", item.label))?;
        bytes_received = bytes_received.saturating_add(chunk.len() as u64);
    }
    file.flush()
        .await
        .map_err(|error| format!("No se pudo finalizar {}: {error}", item.label))?;
    Ok(bytes_received)
}

fn require_https(url: &str) -> Result<(), String> {
    let parsed =
        reqwest::Url::parse(url).map_err(|error| format!("URL de descarga no válida: {error}"))?;
    if parsed.scheme() != "https" {
        return Err("Se rechazó una descarga que no usa HTTPS.".into());
    }
    Ok(())
}

fn validate_sha1(value: &str) -> Result<(), String> {
    if value.len() != 40 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("El manifiesto contiene un SHA-1 no válido.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{safe_relative_path, sha1_bytes};

    #[test]
    fn computes_sha1_for_known_payload() {
        assert_eq!(
            sha1_bytes(b"abc"),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
    }

    #[test]
    fn rejects_paths_that_escape_install_directory() {
        assert!(safe_relative_path("../outside.jar").is_err());
        assert!(safe_relative_path("libraries/../../outside.jar").is_err());
        assert_eq!(
            safe_relative_path("libraries/example.jar").unwrap(),
            std::path::PathBuf::from("libraries/example.jar")
        );
    }
}
