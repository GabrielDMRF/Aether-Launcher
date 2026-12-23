use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use rand::{distr::Alphanumeric, Rng};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::Manager;

const MIN_RAM_MB: u32 = 512;
const MAX_RAM_MB: u32 = 32_768;
const MAX_JVM_ARGUMENTS: usize = 64;
const MAX_COVER_BYTES: usize = 10 * 1024 * 1024;
const MAX_COVER_BASE64_BYTES: usize = ((MAX_COVER_BYTES + 2) / 3) * 4;
const DEFAULT_CUSTOM_COVER_ACCENT: &str = "#c4f269";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInstance {
    pub id: String,
    pub name: String,
    pub version_id: String,
    pub ram_mb: u32,
    pub jvm_args: Vec<String>,
    pub created_at: u64,
    pub game_directory: String,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
    pub loader_profile_id: Option<String>,
    pub java_path: Option<String>,
    pub played_seconds: u64,
    pub cover_id: String,
    pub cover_image_path: Option<String>,
    pub cover_accent: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredInstance {
    id: String,
    name: String,
    version_id: String,
    ram_mb: u32,
    jvm_args: Vec<String>,
    created_at: u64,
    #[serde(default)]
    loader: Option<String>,
    #[serde(default)]
    loader_version: Option<String>,
    #[serde(default)]
    loader_profile_id: Option<String>,
    #[serde(default)]
    java_path: Option<String>,
    #[serde(default)]
    played_seconds: u64,
    #[serde(default = "default_cover_id")]
    cover_id: String,
    #[serde(default)]
    cover_image_extension: Option<String>,
    #[serde(default)]
    cover_accent: Option<String>,
}

pub fn list(app: &tauri::AppHandle) -> Result<Vec<GameInstance>, String> {
    let _guard = registry_lock()?;
    read_registry(app)?
        .into_iter()
        .map(|instance| public_instance(app, instance))
        .collect()
}

pub fn get(app: &tauri::AppHandle, instance_id: &str) -> Result<GameInstance, String> {
    let _guard = registry_lock()?;
    let instance = read_registry(app)?
        .into_iter()
        .find(|instance| instance.id == instance_id)
        .ok_or_else(|| "No se encontró la instancia seleccionada.".to_owned())?;
    public_instance(app, instance)
}

pub fn create(
    app: &tauri::AppHandle,
    name: &str,
    version_id: &str,
    ram_mb: u32,
    jvm_args: Vec<String>,
    cover_id: &str,
    cover_image_base64: Option<&str>,
    cover_accent: Option<&str>,
) -> Result<GameInstance, String> {
    let _guard = registry_lock()?;
    let mut registry = read_registry(app)?;
    let mut instance = new_instance(name, version_id, ram_mb, jvm_args)?;
    set_cover(
        app,
        &mut instance,
        cover_id,
        cover_image_base64,
        cover_accent,
        None,
    )?;
    ensure_game_directory(app, &instance.id)?;
    registry.push(instance.clone());
    write_registry(app, &registry)?;
    public_instance(app, instance)
}

pub fn update(
    app: &tauri::AppHandle,
    instance_id: &str,
    name: &str,
    version_id: &str,
    ram_mb: u32,
    jvm_args: Vec<String>,
    cover_id: Option<&str>,
    cover_image_base64: Option<&str>,
    cover_accent: Option<&str>,
) -> Result<GameInstance, String> {
    let _guard = registry_lock()?;
    let mut registry = read_registry(app)?;
    let instance = registry
        .iter_mut()
        .find(|instance| instance.id == instance_id)
        .ok_or_else(|| "No se encontró la instancia que intentas editar.".to_owned())?;
    set_cover_if_provided(app, instance, cover_id, cover_image_base64, cover_accent)?;
    instance.name = validate_name(name)?;
    let updated_version_id = validate_version_id(version_id)?;
    if instance.version_id != updated_version_id {
        instance.loader = None;
        instance.loader_version = None;
        instance.loader_profile_id = None;
    }
    instance.version_id = updated_version_id;
    instance.ram_mb = validate_ram(ram_mb)?;
    instance.jvm_args = validate_jvm_args(jvm_args)?;
    let updated = instance.clone();
    write_registry(app, &registry)?;
    public_instance(app, updated)
}

pub fn clone_instance(
    app: &tauri::AppHandle,
    instance_id: &str,
    name: &str,
    version_id: &str,
    ram_mb: u32,
    jvm_args: Vec<String>,
    cover_id: &str,
    cover_image_base64: Option<&str>,
    cover_accent: Option<&str>,
) -> Result<GameInstance, String> {
    let _guard = registry_lock()?;
    let mut registry = read_registry(app)?;
    let source = registry
        .iter()
        .find(|instance| instance.id == instance_id)
        .cloned()
        .ok_or_else(|| "No se encontró la instancia que quieres clonar.".to_owned())?;
    let mut clone = new_instance(name, version_id, ram_mb, jvm_args)?;
    clone.created_at = unix_time()?;
    set_cover(
        app,
        &mut clone,
        cover_id,
        cover_image_base64,
        cover_accent,
        Some(&source),
    )?;
    if clone.version_id == source.version_id {
        clone.loader = source.loader;
        clone.loader_version = source.loader_version;
        clone.loader_profile_id = source.loader_profile_id;
        clone.java_path = source.java_path;
    }
    ensure_game_directory(app, &clone.id)?;
    registry.push(clone.clone());
    write_registry(app, &registry)?;
    public_instance(app, clone)
}

pub fn delete(app: &tauri::AppHandle, instance_id: &str) -> Result<(), String> {
    let _guard = registry_lock()?;
    let mut registry = read_registry(app)?;
    if !registry.iter().any(|instance| instance.id == instance_id) {
        return Err("No se encontró la instancia que intentas quitar.".into());
    }
    let root = instances_root(app)?;
    let staged = stage_instance_artifacts(&root, instance_id)?;
    let previous_registry = registry.clone();
    registry.retain(|instance| instance.id != instance_id);
    if let Err(write_error) = write_registry(app, &registry) {
        let registry_restore = write_registry(app, &previous_registry);
        let files_restore = restore_staged_instance_artifacts(&root, instance_id, &staged);
        return match (registry_restore, files_restore) {
            (Ok(()), Ok(())) => Err(write_error),
            (registry_result, files_result) => Err(format!(
                "{write_error} No se pudo completar la reversión del borrado. Registro: {}; archivos: {}",
                registry_result.err().unwrap_or_else(|| "restaurado".to_owned()),
                files_result.err().unwrap_or_else(|| "restaurados".to_owned())
            )),
        };
    }
    if let Err(delete_error) = remove_path(&staged) {
        let registry_restore = write_registry(app, &previous_registry);
        let files_restore = restore_staged_instance_artifacts(&root, instance_id, &staged);
        return match (registry_restore, files_restore) {
            (Ok(()), Ok(())) => Err(format!(
                "No se pudieron borrar todos los datos de la instancia; se restauró en el launcher: {delete_error}"
            )),
            (registry_result, files_result) => Err(format!(
                "No se pudieron borrar todos los datos de la instancia: {delete_error}. Reversión del registro: {}; archivos: {}",
                registry_result.err().unwrap_or_else(|| "restaurado".to_owned()),
                files_result.err().unwrap_or_else(|| "restaurados".to_owned())
            )),
        };
    }
    Ok(())
}

pub fn game_directory(app: &tauri::AppHandle, instance_id: &str) -> Result<PathBuf, String> {
    validate_instance_id(instance_id)?;
    Ok(instances_root(app)?.join(instance_id).join(".minecraft"))
}

pub fn set_loader_profile(
    app: &tauri::AppHandle,
    instance_id: &str,
    loader: &str,
    loader_version: &str,
    profile_id: &str,
) -> Result<GameInstance, String> {
    if !matches!(loader, "fabric" | "forge" | "neoforge" | "quilt") {
        return Err("El loader seleccionado no es válido.".into());
    }
    validate_version_id(loader_version)?;
    validate_version_id(profile_id)?;
    let _guard = registry_lock()?;
    let mut registry = read_registry(app)?;
    let instance = registry
        .iter_mut()
        .find(|instance| instance.id == instance_id)
        .ok_or_else(|| "No se encontró la instancia seleccionada.".to_owned())?;
    instance.loader = Some(loader.to_owned());
    instance.loader_version = Some(loader_version.to_owned());
    instance.loader_profile_id = Some(profile_id.to_owned());
    let updated = instance.clone();
    write_registry(app, &registry)?;
    public_instance(app, updated)
}

pub fn clear_loader(app: &tauri::AppHandle, instance_id: &str) -> Result<GameInstance, String> {
    let _guard = registry_lock()?;
    let mut registry = read_registry(app)?;
    let instance = registry
        .iter_mut()
        .find(|instance| instance.id == instance_id)
        .ok_or_else(|| "No se encontró la instancia seleccionada.".to_owned())?;
    instance.loader = None;
    instance.loader_version = None;
    instance.loader_profile_id = None;
    let updated = instance.clone();
    write_registry(app, &registry)?;
    public_instance(app, updated)
}

pub fn set_java_path(
    app: &tauri::AppHandle,
    instance_id: &str,
    java_path: Option<&str>,
) -> Result<GameInstance, String> {
    let validated_path = java_path
        .filter(|path| !path.trim().is_empty())
        .map(validate_java_path)
        .transpose()?;
    let _guard = registry_lock()?;
    let mut registry = read_registry(app)?;
    let instance = registry
        .iter_mut()
        .find(|instance| instance.id == instance_id)
        .ok_or_else(|| "No se encontró la instancia seleccionada.".to_owned())?;
    instance.java_path = validated_path;
    let updated = instance.clone();
    write_registry(app, &registry)?;
    public_instance(app, updated)
}

pub fn record_play_time(
    app: &tauri::AppHandle,
    instance_id: &str,
    played_seconds: u64,
) -> Result<GameInstance, String> {
    let _guard = registry_lock()?;
    let mut registry = read_registry(app)?;
    let instance = registry
        .iter_mut()
        .find(|instance| instance.id == instance_id)
        .ok_or_else(|| "No se encontró la instancia para guardar el tiempo jugado.".to_owned())?;
    instance.played_seconds = instance.played_seconds.saturating_add(played_seconds);
    let updated = instance.clone();
    write_registry(app, &registry)?;
    public_instance(app, updated)
}

fn new_instance(
    name: &str,
    version_id: &str,
    ram_mb: u32,
    jvm_args: Vec<String>,
) -> Result<StoredInstance, String> {
    Ok(StoredInstance {
        id: new_id(),
        name: validate_name(name)?,
        version_id: validate_version_id(version_id)?,
        ram_mb: validate_ram(ram_mb)?,
        jvm_args: validate_jvm_args(jvm_args)?,
        created_at: unix_time()?,
        loader: None,
        loader_version: None,
        loader_profile_id: None,
        java_path: None,
        played_seconds: 0,
        cover_id: default_cover_id(),
        cover_image_extension: None,
        cover_accent: None,
    })
}

fn default_cover_id() -> String {
    "forest".to_owned()
}

fn validate_cover_id(value: &str) -> Result<&str, String> {
    if matches!(
        value,
        "forest" | "nether" | "end" | "desert" | "ocean" | "snow" | "custom"
    ) {
        Ok(value)
    } else {
        Err("La portada seleccionada no es válida.".into())
    }
}

fn set_cover(
    app: &tauri::AppHandle,
    instance: &mut StoredInstance,
    cover_id: &str,
    image_base64: Option<&str>,
    cover_accent: Option<&str>,
    source: Option<&StoredInstance>,
) -> Result<(), String> {
    let cover_id = validate_cover_id(cover_id)?;
    if cover_id != "custom" && image_base64.is_some() {
        return Err("La imagen personalizada no coincide con la portada seleccionada.".into());
    }
    if cover_id != "custom" && cover_accent.is_some() {
        return Err("El color personalizado no coincide con la portada seleccionada.".into());
    }

    let (extension, accent) = if cover_id != "custom" {
        (None, None)
    } else if let Some(encoded) = image_base64 {
        validate_cover_base64_length(encoded)?;
        let bytes = BASE64_STANDARD
            .decode(encoded)
            .map_err(|error| format!("La imagen de portada no es válida: {error}"))?;
        let extension = cover_image_extension(&bytes)?;
        let accent =
            validate_cover_accent(cover_accent.ok_or_else(|| {
                "No se pudo calcular el color de la imagen de portada.".to_owned()
            })?)?;
        write_custom_cover(app, &instance.id, extension, &bytes)?;
        (Some(extension.to_owned()), Some(accent))
    } else if instance.cover_id == "custom" {
        let extension = valid_cover_extension(instance.cover_image_extension.as_deref())?;
        let path = custom_cover_path(app, &instance.id, extension)?;
        if !path.is_file() {
            return Err(
                "No se encontró la imagen personalizada actual. Selecciona otra imagen.".into(),
            );
        }
        let accent = cover_accent
            .map(validate_cover_accent)
            .transpose()?
            .or_else(|| instance.cover_accent.clone())
            .ok_or_else(|| "No se encontró el color de la portada personalizada.".to_owned())?;
        (Some(extension.to_owned()), Some(accent))
    } else if let Some(source) = source.filter(|source| source.cover_id == "custom") {
        let extension = valid_cover_extension(source.cover_image_extension.as_deref())?;
        let source_path = custom_cover_path(app, &source.id, extension)?;
        if !source_path.is_file() {
            return Err("No se encontró la imagen personalizada que intentas clonar.".into());
        }
        let target_path = custom_cover_path(app, &instance.id, extension)?;
        let parent = target_path
            .parent()
            .ok_or_else(|| "No se pudo resolver la carpeta de portadas.".to_owned())?;
        fs::create_dir_all(parent)
            .map_err(|error| format!("No se pudo crear la carpeta de portadas: {error}"))?;
        fs::copy(&source_path, &target_path)
            .map_err(|error| format!("No se pudo copiar la portada personalizada: {error}"))?;
        let accent = cover_accent
            .map(validate_cover_accent)
            .transpose()?
            .or_else(|| source.cover_accent.clone())
            .ok_or_else(|| {
                "No se encontró el color de la portada que intentas clonar.".to_owned()
            })?;
        (Some(extension.to_owned()), Some(accent))
    } else {
        return Err("Selecciona una imagen para usar una portada personalizada.".into());
    };

    instance.cover_id = cover_id.to_owned();
    instance.cover_image_extension = extension;
    instance.cover_accent = accent;
    Ok(())
}

fn set_cover_if_provided(
    app: &tauri::AppHandle,
    instance: &mut StoredInstance,
    cover_id: Option<&str>,
    image_base64: Option<&str>,
    cover_accent: Option<&str>,
) -> Result<(), String> {
    let Some(cover_id) = validate_optional_cover_update(cover_id, image_base64, cover_accent)?
    else {
        return Ok(());
    };

    set_cover(app, instance, cover_id, image_base64, cover_accent, None)
}

fn validate_optional_cover_update<'a>(
    cover_id: Option<&'a str>,
    image_base64: Option<&str>,
    cover_accent: Option<&str>,
) -> Result<Option<&'a str>, String> {
    if cover_id.is_none() && (image_base64.is_some() || cover_accent.is_some()) {
        return Err(
            "Debes seleccionar una portada al enviar una imagen o un color personalizado.".into(),
        );
    }
    Ok(cover_id)
}

fn validate_cover_accent(value: &str) -> Result<String, String> {
    if value.len() != 7
        || !value.starts_with('#')
        || !value[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("El color derivado de la portada no es válido.".into());
    }
    Ok(value.to_ascii_lowercase())
}

fn validate_cover_base64_length(encoded: &str) -> Result<(), String> {
    if encoded.len() > MAX_COVER_BASE64_BYTES {
        return Err("La imagen de portada no puede superar 10 MiB.".into());
    }
    Ok(())
}

fn cover_image_extension(bytes: &[u8]) -> Result<&'static str, String> {
    if bytes.len() > MAX_COVER_BYTES {
        return Err("La imagen de portada no puede superar 10 MiB.".into());
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Ok("jpg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Ok("webp")
    } else {
        Err("La portada debe ser una imagen PNG, JPEG o WebP válida.".into())
    }
}

fn valid_cover_extension(value: Option<&str>) -> Result<&'static str, String> {
    match value {
        Some("png") => Ok("png"),
        Some("jpg") => Ok("jpg"),
        Some("webp") => Ok("webp"),
        _ => Err("La extensión de la portada personalizada no es válida.".into()),
    }
}

fn custom_cover_path(
    app: &tauri::AppHandle,
    instance_id: &str,
    extension: &str,
) -> Result<PathBuf, String> {
    validate_instance_id(instance_id)?;
    let extension = valid_cover_extension(Some(extension))?;
    Ok(instances_root(app)?
        .join("covers")
        .join(format!("{instance_id}.{extension}")))
}

fn write_custom_cover(
    app: &tauri::AppHandle,
    instance_id: &str,
    extension: &str,
    bytes: &[u8],
) -> Result<(), String> {
    let path = custom_cover_path(app, instance_id, extension)?;
    let parent = path
        .parent()
        .ok_or_else(|| "No se pudo resolver la carpeta de portadas.".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("No se pudo crear la carpeta de portadas: {error}"))?;
    fs::write(path, bytes)
        .map_err(|error| format!("No se pudo guardar la portada personalizada: {error}"))
}

fn validate_java_path(value: &str) -> Result<String, String> {
    let path = value.trim();
    if path.len() > 4096 || path.chars().any(char::is_control) {
        return Err(
            "La ruta de Java supera el tamaño permitido o contiene caracteres no válidos.".into(),
        );
    }
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        return Err("La ruta de Java debe ser absoluta.".into());
    }
    let path = path
        .canonicalize()
        .map_err(|error| format!("No se pudo encontrar el ejecutable Java indicado: {error}"))?;
    if !path.is_file() {
        return Err("La ruta seleccionada no es un archivo ejecutable.".into());
    }
    Ok(path.to_string_lossy().into_owned())
}

fn validate_name(value: &str) -> Result<String, String> {
    let name = value.trim();
    let length = name.chars().count();
    if !(2..=32).contains(&length) || name.chars().any(char::is_control) {
        return Err("El nombre debe tener entre 2 y 32 caracteres.".into());
    }
    Ok(name.to_owned())
}

fn validate_version_id(value: &str) -> Result<String, String> {
    if value.is_empty()
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+'))
    {
        return Err("El identificador de versión no es válido.".into());
    }
    Ok(value.to_owned())
}

fn validate_instance_id(value: &str) -> Result<(), String> {
    if value.is_empty()
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err("El identificador de instancia no es válido.".into());
    }
    Ok(())
}

fn validate_ram(ram_mb: u32) -> Result<u32, String> {
    if !(MIN_RAM_MB..=MAX_RAM_MB).contains(&ram_mb) {
        return Err(format!(
            "La memoria debe estar entre {MIN_RAM_MB} MB y {MAX_RAM_MB} MB."
        ));
    }
    Ok(ram_mb)
}

fn validate_jvm_args(arguments: Vec<String>) -> Result<Vec<String>, String> {
    if arguments.len() > MAX_JVM_ARGUMENTS {
        return Err(format!(
            "Se permiten como máximo {MAX_JVM_ARGUMENTS} argumentos JVM."
        ));
    }
    let mut validated = Vec::with_capacity(arguments.len());
    for argument in arguments {
        let argument = argument.trim().to_owned();
        if argument.is_empty() {
            continue;
        }
        if argument.len() > 1024 || argument.contains('\0') {
            return Err("Un argumento JVM supera el tamaño permitido o no es válido.".into());
        }
        if matches!(
            argument.as_str(),
            "-cp" | "-classpath" | "--class-path" | "-jar"
        ) || argument.starts_with("-cp=")
            || argument.starts_with("-classpath=")
            || argument.starts_with("--class-path=")
            || argument.starts_with("-Xms")
            || argument.starts_with("-Xmx")
            || argument.starts_with("-Djava.library.path")
        {
            return Err(
                "La memoria, classpath y ruta de natives se configuran desde el launcher.".into(),
            );
        }
        validated.push(argument);
    }
    Ok(validated)
}

fn instances_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("No se pudo encontrar la carpeta de datos: {error}"))?;
    Ok(app_data.join("instances"))
}

fn registry_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(instances_root(app)?.join("instances.json"))
}

fn ensure_game_directory(app: &tauri::AppHandle, instance_id: &str) -> Result<(), String> {
    let directory = game_directory(app, instance_id)?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("No se pudo crear la carpeta de la instancia: {error}"))
}

fn remove_instance_artifacts(root: &Path, instance_id: &str) -> Result<(), String> {
    let staged = stage_instance_artifacts(root, instance_id)?;
    remove_path(&staged)
        .map_err(|error| format!("No se pudieron borrar todos los datos de la instancia: {error}"))
}

fn stage_instance_artifacts(root: &Path, instance_id: &str) -> Result<PathBuf, String> {
    validate_instance_id(instance_id)?;
    let staging = root.join(format!(".deleting-{instance_id}-{}", new_id()));
    fs::create_dir(&staging)
        .map_err(|error| format!("No se pudo preparar el borrado de la instancia: {error}"))?;

    let cover_directory = root.join("covers");
    let staged_cover_directory = staging.join("covers");
    if let Err(error) = fs::create_dir(&staged_cover_directory) {
        let cleanup = remove_path(&staging);
        return match cleanup {
            Ok(()) => Err(format!("No se pudo preparar el borrado de portadas: {error}")),
            Err(cleanup_error) => Err(format!(
                "No se pudo preparar el borrado de portadas: {error}. Tampoco se pudo limpiar la preparación: {cleanup_error}"
            )),
        };
    }

    let mut paths = vec![(root.join(instance_id), staging.join("instance"))];
    for extension in ["png", "jpg", "webp"] {
        paths.push((
            cover_directory.join(format!("{instance_id}.{extension}")),
            staged_cover_directory.join(format!("{instance_id}.{extension}")),
        ));
    }
    for (source, destination) in &paths {
        match fs::symlink_metadata(source) {
            Ok(_) => {
                if let Err(error) = fs::rename(source, destination) {
                    let rollback = restore_staged_instance_artifacts(root, instance_id, &staging);
                    return match rollback {
                        Ok(()) => Err(format!("No se pudieron apartar los datos de la instancia: {error}")),
                        Err(rollback_error) => Err(format!(
                            "No se pudieron apartar los datos de la instancia: {error}. Tampoco se pudieron restaurar todos los archivos: {rollback_error}"
                        )),
                    };
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                let rollback = restore_staged_instance_artifacts(root, instance_id, &staging);
                return match rollback {
                    Ok(()) => Err(format!("No se pudieron revisar los datos de la instancia: {error}")),
                    Err(rollback_error) => Err(format!(
                        "No se pudieron revisar los datos de la instancia: {error}. Tampoco se pudieron restaurar todos los archivos: {rollback_error}"
                    )),
                };
            }
        }
    }
    Ok(staging)
}

fn restore_staged_instance_artifacts(
    root: &Path,
    instance_id: &str,
    staging: &Path,
) -> Result<(), String> {
    validate_instance_id(instance_id)?;
    let staged_cover_directory = staging.join("covers");
    let cover_directory = root.join("covers");
    let mut failures = Vec::new();
    let instance_source = staging.join("instance");
    let instance_destination = root.join(instance_id);
    match fs::symlink_metadata(&instance_source) {
        Ok(_) => {
            if let Err(error) = fs::rename(&instance_source, &instance_destination) {
                failures.push(format!("{}: {error}", instance_destination.display()));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => failures.push(format!("{}: {error}", instance_source.display())),
    }
    if let Err(error) = fs::create_dir_all(&cover_directory) {
        failures.push(format!("{}: {error}", cover_directory.display()));
    } else {
        for extension in ["png", "jpg", "webp"] {
            let source = staged_cover_directory.join(format!("{instance_id}.{extension}"));
            let destination = cover_directory.join(format!("{instance_id}.{extension}"));
            match fs::symlink_metadata(&source) {
                Ok(_) => {
                    if let Err(error) = fs::rename(&source, &destination) {
                        failures.push(format!("{}: {error}", destination.display()));
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => failures.push(format!("{}: {error}", source.display())),
            }
        }
    }
    if failures.is_empty() {
        remove_path(staging)
            .map_err(|error| format!("No se pudo limpiar el borrado revertido: {error}"))?;
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

fn remove_path(path: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn read_registry(app: &tauri::AppHandle) -> Result<Vec<StoredInstance>, String> {
    let path = registry_path(app)?;
    let backup = backup_path(&path);
    if !path.exists() && backup.exists() {
        fs::rename(&backup, &path)
            .map_err(|error| format!("No se pudo recuperar el registro de instancias: {error}"))?;
    }
    let contents = match fs::read(&path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(format!(
                "No se pudo leer el registro de instancias: {error}"
            ))
        }
    };
    let mut registry: Vec<StoredInstance> = serde_json::from_slice(&contents)
        .map_err(|error| format!("El registro de instancias no es válido: {error}"))?;
    for instance in &mut registry {
        migrate_custom_cover_accent(instance);
        validate_instance_id(&instance.id)?;
        validate_name(&instance.name)?;
        validate_version_id(&instance.version_id)?;
        validate_ram(instance.ram_mb)?;
        validate_jvm_args(instance.jvm_args.clone())?;
        validate_loader_configuration(instance)?;
        validate_stored_cover(instance)?;
    }
    Ok(registry)
}

fn migrate_custom_cover_accent(instance: &mut StoredInstance) {
    if instance.cover_id == "custom" && instance.cover_accent.is_none() {
        instance.cover_accent = Some(DEFAULT_CUSTOM_COVER_ACCENT.to_owned());
    }
}

fn validate_stored_cover(instance: &StoredInstance) -> Result<(), String> {
    validate_cover_id(&instance.cover_id)?;
    match (
        instance.cover_id.as_str(),
        instance.cover_image_extension.as_deref(),
    ) {
        ("custom", Some(extension)) => {
            valid_cover_extension(Some(extension))?;
            validate_cover_accent(instance.cover_accent.as_deref().ok_or_else(|| {
                "El registro no contiene el color de la portada personalizada.".to_owned()
            })?)?;
            Ok(())
        }
        ("custom", None) => {
            Err("El registro no contiene la extensión de la portada personalizada.".into())
        }
        (_, None) if instance.cover_accent.is_none() => Ok(()),
        (_, None) | (_, Some(_)) => {
            Err("El registro combina una portada integrada con datos personalizados.".into())
        }
    }
}

fn validate_loader_configuration(instance: &StoredInstance) -> Result<(), String> {
    match (
        instance.loader.as_deref(),
        instance.loader_version.as_deref(),
        instance.loader_profile_id.as_deref(),
    ) {
        (None, None, None) => Ok(()),
        (Some(loader), Some(version), Some(profile_id))
            if matches!(loader, "fabric" | "forge" | "neoforge" | "quilt") =>
        {
            validate_version_id(version)?;
            validate_version_id(profile_id)?;
            Ok(())
        }
        _ => Err(
            "El registro de la instancia contiene una configuración de loader incompleta.".into(),
        ),
    }
}

fn write_registry(app: &tauri::AppHandle, registry: &[StoredInstance]) -> Result<(), String> {
    let path = registry_path(app)?;
    let parent = path
        .parent()
        .ok_or_else(|| "No se pudo resolver el directorio de instancias.".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("No se pudo guardar el registro de instancias: {error}"))?;
    let temporary = parent.join("instances.json.tmp");
    let backup = backup_path(&path);
    let contents = serde_json::to_vec_pretty(registry)
        .map_err(|error| format!("No se pudo serializar el registro de instancias: {error}"))?;
    fs::write(&temporary, contents)
        .map_err(|error| format!("No se pudo escribir el registro de instancias: {error}"))?;
    if path.exists() {
        if backup.exists() {
            fs::remove_file(&backup)
                .map_err(|error| format!("No se pudo rotar el registro de instancias: {error}"))?;
        }
        fs::rename(&path, &backup)
            .map_err(|error| format!("No se pudo respaldar el registro de instancias: {error}"))?;
    }
    if let Err(error) = fs::rename(&temporary, &path) {
        if backup.exists() {
            let _ = fs::rename(&backup, &path);
        }
        return Err(format!(
            "No se pudo actualizar el registro de instancias: {error}"
        ));
    }
    if backup.exists() {
        fs::remove_file(&backup)
            .map_err(|error| format!("No se pudo limpiar el respaldo del registro: {error}"))?;
    }
    Ok(())
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

fn public_instance(
    app: &tauri::AppHandle,
    instance: StoredInstance,
) -> Result<GameInstance, String> {
    let game_directory = game_directory(app, &instance.id)?;
    let cover_image_path = if instance.cover_id == "custom" {
        let extension = valid_cover_extension(instance.cover_image_extension.as_deref())?;
        Some(
            custom_cover_path(app, &instance.id, extension)?
                .to_string_lossy()
                .into_owned(),
        )
    } else {
        None
    };
    Ok(GameInstance {
        id: instance.id,
        name: instance.name,
        version_id: instance.version_id,
        ram_mb: instance.ram_mb,
        jvm_args: instance.jvm_args,
        created_at: instance.created_at,
        game_directory: game_directory.to_string_lossy().into_owned(),
        loader: instance.loader,
        loader_version: instance.loader_version,
        loader_profile_id: instance.loader_profile_id,
        java_path: instance.java_path,
        played_seconds: instance.played_seconds,
        cover_id: instance.cover_id,
        cover_image_path,
        cover_accent: instance.cover_accent,
    })
}

fn registry_lock() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .map_err(|error| format!("No se pudo bloquear el registro de instancias: {error}"))
}

fn new_id() -> String {
    let suffix = rand::rng()
        .sample_iter(&Alphanumeric)
        .take(10)
        .map(char::from)
        .collect::<String>()
        .to_ascii_lowercase();
    format!("instance-{suffix}")
}

fn unix_time() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|error| format!("El reloj del sistema no es válido: {error}"))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{
        cover_image_extension, validate_cover_accent, validate_cover_base64_length,
        validate_cover_id, validate_jvm_args, validate_name, validate_ram, validate_version_id,
        MAX_COVER_BASE64_BYTES, MAX_COVER_BYTES,
    };

    #[test]
    fn older_instance_records_default_new_runtime_and_playtime_fields() {
        let instance: super::StoredInstance = serde_json::from_value(serde_json::json!({
            "id": "instance-test",
            "name": "Test instance",
            "versionId": "1.21.1",
            "ramMb": 2048,
            "jvmArgs": [],
            "createdAt": 1,
            "loader": null,
            "loaderVersion": null,
            "loaderProfileId": null
        }))
        .unwrap();

        assert!(instance.java_path.is_none());
        assert_eq!(instance.played_seconds, 0);
        assert_eq!(instance.cover_id, "forest");
        assert!(instance.cover_image_extension.is_none());
        assert!(instance.cover_accent.is_none());
    }

    #[test]
    fn older_custom_cover_records_receive_a_default_accent() {
        let mut instance: super::StoredInstance = serde_json::from_value(serde_json::json!({
            "id": "instance-test",
            "name": "Test instance",
            "versionId": "1.21.1",
            "ramMb": 2048,
            "jvmArgs": [],
            "createdAt": 1,
            "coverId": "custom",
            "coverImageExtension": "png"
        }))
        .unwrap();

        super::migrate_custom_cover_accent(&mut instance);
        assert_eq!(instance.cover_accent.as_deref(), Some("#c4f269"));
        assert!(super::validate_stored_cover(&instance).is_ok());
    }

    #[test]
    fn validates_instance_configuration() {
        assert_eq!(validate_name("  Mi mundo  ").unwrap(), "Mi mundo");
        assert!(validate_name("x").is_err());
        assert!(validate_version_id("1.21.5").is_ok());
        assert!(validate_version_id("../outside").is_err());
        assert!(validate_ram(2048).is_ok());
        assert!(validate_ram(128).is_err());
    }

    #[test]
    fn new_instances_keep_the_entered_display_name() {
        let instance = super::new_instance("  Survival  ", "1.21.1", 2048, Vec::new()).unwrap();
        assert_eq!(instance.name, "Survival");
        assert_ne!(instance.name, instance.id);
    }

    #[test]
    fn deleting_an_instance_removes_its_folder_and_all_cover_formats() {
        let root = std::env::temp_dir().join(format!("aether-delete-test-{}", super::new_id()));
        let instance_id = "instance-delete-test";
        let mods_directory = root.join(instance_id).join(".minecraft").join("mods");
        let covers_directory = root.join("covers");
        fs::create_dir_all(&mods_directory).unwrap();
        fs::create_dir_all(&covers_directory).unwrap();
        fs::write(mods_directory.join("example.jar"), b"mod").unwrap();
        for extension in ["png", "jpg", "webp"] {
            fs::write(
                covers_directory.join(format!("{instance_id}.{extension}")),
                b"cover",
            )
            .unwrap();
        }

        super::remove_instance_artifacts(&root, instance_id).unwrap();

        assert!(!root.join(instance_id).exists());
        for extension in ["png", "jpg", "webp"] {
            assert!(!covers_directory
                .join(format!("{instance_id}.{extension}"))
                .exists());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn deleting_an_instance_rejects_path_traversal_ids() {
        let root = std::env::temp_dir().join(format!("aether-delete-test-{}", super::new_id()));
        assert!(super::remove_instance_artifacts(&root, "../outside").is_err());
    }

    #[test]
    fn prevents_jvm_arguments_from_overriding_launcher_managed_options() {
        assert!(validate_jvm_args(vec!["-XX:+UseG1GC".into()]).is_ok());
        assert!(validate_jvm_args(vec!["-Xmx8G".into()]).is_err());
        assert!(validate_jvm_args(vec!["-cp".into()]).is_err());
    }

    #[test]
    fn validates_persisted_loader_profile_as_an_all_or_nothing_setting() {
        let mut instance = super::StoredInstance {
            id: "instance-test".into(),
            name: "Test instance".into(),
            version_id: "1.21.1".into(),
            ram_mb: 2048,
            jvm_args: Vec::new(),
            created_at: 1,
            loader: Some("fabric".into()),
            loader_version: Some("0.16.0".into()),
            loader_profile_id: Some("fabric-loader-0.16.0-1.21.1".into()),
            java_path: None,
            played_seconds: 0,
            cover_id: "forest".into(),
            cover_image_extension: None,
            cover_accent: None,
        };
        assert!(super::validate_loader_configuration(&instance).is_ok());
        instance.loader_profile_id = None;
        assert!(super::validate_loader_configuration(&instance).is_err());
    }

    #[test]
    fn validates_cover_ids_and_custom_image_signatures() {
        assert_eq!(validate_cover_id("forest").unwrap(), "forest");
        assert!(validate_cover_id("../outside").is_err());
        assert_eq!(
            cover_image_extension(b"\x89PNG\r\n\x1a\nrest").unwrap(),
            "png"
        );
        assert_eq!(cover_image_extension(b"\xff\xd8\xffrest").unwrap(), "jpg");
        assert_eq!(cover_image_extension(b"RIFF0000WEBPrest").unwrap(), "webp");
        assert!(cover_image_extension(b"not an image").is_err());
        let mut maximum_sized_png = vec![0; MAX_COVER_BYTES];
        maximum_sized_png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        assert_eq!(cover_image_extension(&maximum_sized_png).unwrap(), "png");
        maximum_sized_png.push(0);
        assert_eq!(
            cover_image_extension(&maximum_sized_png).unwrap_err(),
            "La imagen de portada no puede superar 10 MiB."
        );
        assert!(validate_cover_base64_length(&"A".repeat(MAX_COVER_BASE64_BYTES)).is_ok());
        assert_eq!(
            validate_cover_base64_length(&"A".repeat(MAX_COVER_BASE64_BYTES + 1)).unwrap_err(),
            "La imagen de portada no puede superar 10 MiB."
        );
    }

    #[test]
    fn omitted_cover_update_preserves_existing_cover_and_rejects_partial_edits() {
        let mut instance =
            super::new_instance("Test instance", "1.21.1", 2048, Vec::new()).unwrap();
        instance.cover_id = "custom".into();
        instance.cover_image_extension = Some("webp".into());
        instance.cover_accent = Some("#123456".into());

        assert_eq!(
            super::validate_optional_cover_update(None, None, None).unwrap(),
            None
        );
        assert_eq!(instance.cover_id, "custom");
        assert_eq!(instance.cover_image_extension.as_deref(), Some("webp"));
        assert_eq!(instance.cover_accent.as_deref(), Some("#123456"));
        assert!(super::validate_optional_cover_update(None, Some("image"), None).is_err());
        assert!(super::validate_optional_cover_update(None, None, Some("#abcdef")).is_err());
        assert_eq!(
            super::validate_optional_cover_update(
                Some("custom"),
                Some("encoded-image"),
                Some("#abcdef")
            )
            .unwrap(),
            Some("custom")
        );
    }

    #[test]
    fn validates_and_normalizes_custom_cover_accents() {
        assert_eq!(validate_cover_accent("#C4F269").unwrap(), "#c4f269");
        assert!(validate_cover_accent("c4f269").is_err());
        assert!(validate_cover_accent("#xyzxyz").is_err());
    }
}
