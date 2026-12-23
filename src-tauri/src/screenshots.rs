use crate::instances;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use tauri::AppHandle;
use tokio::fs;

const MAX_SCREENSHOT_BYTES: u64 = 24 * 1024 * 1024;
const MAX_SCREENSHOT_COUNT: usize = 1000;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotInfo {
    pub filename: String,
    pub size_bytes: u64,
    pub modified_at: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotImage {
    pub filename: String,
    pub mime_type: String,
    pub data_base64: String,
}

pub async fn list(app: &AppHandle, instance_id: &str) -> Result<Vec<ScreenshotInfo>, String> {
    let directory = screenshot_directory(app, instance_id)?;
    let mut entries = match fs::read_dir(&directory).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("No se pudo leer la carpeta de capturas: {error}")),
    };
    let mut screenshots = Vec::new();
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|error| format!("No se pudo enumerar las capturas: {error}"))?
    {
        if !entry
            .file_type()
            .await
            .map_err(|error| format!("No se pudo revisar una captura: {error}"))?
            .is_file()
        {
            continue;
        }
        let filename = entry.file_name().to_string_lossy().into_owned();
        if screenshot_mime_type(&filename).is_none() {
            continue;
        }
        let metadata = entry
            .metadata()
            .await
            .map_err(|error| format!("No se pudieron leer los detalles de {filename}: {error}"))?;
        let modified_at = metadata
            .modified()
            .map_err(|error| format!("No se pudo obtener la fecha de {filename}: {error}"))?
            .duration_since(UNIX_EPOCH)
            .map_err(|error| format!("La fecha de {filename} no es válida: {error}"))?
            .as_secs();
        screenshots.push(ScreenshotInfo {
            filename,
            size_bytes: metadata.len(),
            modified_at,
        });
        if screenshots.len() > MAX_SCREENSHOT_COUNT {
            return Err("La carpeta contiene más de 1.000 capturas compatibles.".into());
        }
    }
    screenshots.sort_by(|left, right| right.modified_at.cmp(&left.modified_at));
    screenshots.truncate(200);
    Ok(screenshots)
}

pub async fn read(
    app: &AppHandle,
    instance_id: &str,
    filename: &str,
) -> Result<ScreenshotImage, String> {
    let mime_type = screenshot_mime_type(filename)
        .ok_or_else(|| "El formato de captura no es compatible.".to_owned())?;
    let path = screenshot_directory(app, instance_id)?.join(filename);
    let metadata = fs::symlink_metadata(&path)
        .await
        .map_err(|error| format!("No se pudo abrir la captura {filename}: {error}"))?;
    if !metadata.file_type().is_file() {
        return Err("La ruta seleccionada no es un archivo de captura normal.".into());
    }
    if metadata.len() > MAX_SCREENSHOT_BYTES {
        return Err("La captura supera el límite de visualización de 24 MB.".into());
    }
    let bytes = fs::read(&path)
        .await
        .map_err(|error| format!("No se pudo leer la captura {filename}: {error}"))?;
    if bytes.len() as u64 > MAX_SCREENSHOT_BYTES {
        return Err("La captura supera el límite de visualización de 24 MB.".into());
    }
    Ok(ScreenshotImage {
        filename: filename.to_owned(),
        mime_type: mime_type.to_owned(),
        data_base64: STANDARD.encode(bytes),
    })
}

fn screenshot_directory(app: &AppHandle, instance_id: &str) -> Result<PathBuf, String> {
    let instance = instances::get(app, instance_id)?;
    Ok(Path::new(&instance.game_directory).join("screenshots"))
}

fn screenshot_mime_type(filename: &str) -> Option<&'static str> {
    if filename.is_empty()
        || filename.len() > 255
        || filename
            .chars()
            .any(|character| character.is_control() || matches!(character, '/' | '\\' | ':'))
        || Path::new(filename).file_name()?.to_str()? != filename
    {
        return None;
    }
    let extension = Path::new(filename)
        .extension()?
        .to_str()?
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::screenshot_mime_type;

    #[test]
    fn accepts_only_image_files_with_plain_filenames() {
        assert_eq!(screenshot_mime_type("2026-12-18.png"), Some("image/png"));
        assert_eq!(screenshot_mime_type("world.jpeg"), Some("image/jpeg"));
        assert_eq!(screenshot_mime_type("../secret.png"), None);
        assert_eq!(screenshot_mime_type(r"..\secret.png"), None);
        assert_eq!(screenshot_mime_type("notes.txt"), None);
    }
}
