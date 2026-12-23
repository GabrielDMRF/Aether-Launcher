use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures_util::StreamExt;
use rand::{distr::Alphanumeric, Rng};
use reqwest::{redirect::Policy, Client, Url};
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::PathBuf, sync::Mutex, time::Duration};
use tauri::Manager;

const MAX_SKIN_BYTES: usize = 1024 * 1024;
const TEXTURES_HOST: &str = "textures.minecraft.net";
const MINECRAFT_PROFILE_LOOKUP: &str =
    "https://api.minecraftservices.com/minecraft/profile/lookup/name";
const MOJANG_PROFILE: &str = "https://api.mojang.com/users/profiles/minecraft";
const SESSION_PROFILE: &str = "https://sessionserver.mojang.com/session/minecraft/profile";

static LIBRARY_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct SkinRecord {
    id: String,
    name: String,
    #[serde(default)]
    source_texture_url: Option<String>,
    #[serde(default)]
    active_texture_urls: Vec<String>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct SkinLibrary {
    #[serde(default)]
    skins: Vec<SkinRecord>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinLibraryEntry {
    pub id: String,
    pub name: String,
    pub data_base64: String,
    pub width: u32,
    pub height: u32,
    pub active: bool,
}

#[derive(Deserialize)]
struct MojangUserProfile {
    id: String,
}

#[derive(Deserialize)]
struct SessionProfile {
    properties: Vec<SessionProperty>,
}

#[derive(Deserialize)]
struct SessionProperty {
    name: String,
    value: String,
}

#[derive(Deserialize)]
struct TexturesProperty {
    textures: Textures,
}

#[derive(Deserialize)]
struct Textures {
    #[serde(rename = "SKIN")]
    skin: Option<TextureEntry>,
}

#[derive(Deserialize)]
struct TextureEntry {
    url: String,
}

pub fn list(
    app: &tauri::AppHandle,
    active_texture_url: Option<&str>,
) -> Result<Vec<SkinLibraryEntry>, String> {
    let _guard = library_lock()?;
    let root = library_dir(app)?;
    let library = read_library(&root)?;
    library
        .skins
        .into_iter()
        .map(|skin| {
            let bytes = fs::read(skin_path(&root, &skin.id)?)
                .map_err(|error| format!("No se pudo leer la skin «{}»: {error}", skin.name))?;
            let (width, height) = validate_png(&bytes)?;
            Ok(SkinLibraryEntry {
                active: active_texture_url.is_some_and(|url| {
                    skin.source_texture_url.as_deref() == Some(url)
                        || skin
                            .active_texture_urls
                            .iter()
                            .any(|saved_url| saved_url == url)
                }),
                id: skin.id,
                name: skin.name,
                data_base64: STANDARD.encode(bytes),
                width,
                height,
            })
        })
        .collect()
}

pub fn save(
    app: &tauri::AppHandle,
    name: &str,
    data_base64: &str,
) -> Result<SkinLibraryEntry, String> {
    let image = decode_skin(data_base64)?;
    store_image(app, name, &image, None)
}

pub fn rename(app: &tauri::AppHandle, skin_id: &str, name: &str) -> Result<(), String> {
    let name = validate_name(name)?;
    validate_id(skin_id)?;
    let _guard = library_lock()?;
    let root = library_dir(app)?;
    let mut library = read_library(&root)?;
    let skin = library
        .skins
        .iter_mut()
        .find(|skin| skin.id == skin_id)
        .ok_or_else(|| "La skin ya no está en la biblioteca.".to_owned())?;
    skin.name = name;
    write_library(&root, &library)
}

pub fn delete(app: &tauri::AppHandle, skin_id: &str) -> Result<(), String> {
    validate_id(skin_id)?;
    let _guard = library_lock()?;
    let root = library_dir(app)?;
    let mut library = read_library(&root)?;
    let original_len = library.skins.len();
    library.skins.retain(|skin| skin.id != skin_id);
    if library.skins.len() == original_len {
        return Err("La skin ya no está en la biblioteca.".into());
    }

    write_library(&root, &library)?;
    let path = skin_path(&root, skin_id)?;
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!(
            "La skin se quitó de la biblioteca, pero no se pudo borrar su archivo: {error}"
        )),
    }
}

pub fn mark_active(app: &tauri::AppHandle, skin_id: &str, texture_url: &str) -> Result<(), String> {
    validate_id(skin_id)?;
    validate_texture_url(texture_url)?;
    let _guard = library_lock()?;
    let root = library_dir(app)?;
    let mut library = read_library(&root)?;
    let skin = library
        .skins
        .iter_mut()
        .find(|skin| skin.id == skin_id)
        .ok_or_else(|| "La skin aplicada ya no está en la biblioteca.".to_owned())?;
    if !skin
        .active_texture_urls
        .iter()
        .any(|saved_url| saved_url == texture_url)
    {
        skin.active_texture_urls.push(texture_url.to_owned());
    }
    write_library(&root, &library)
}

pub async fn import_from_url(
    app: &tauri::AppHandle,
    name: &str,
    source_url: &str,
) -> Result<SkinLibraryEntry, String> {
    let url = validate_texture_url(source_url)?;
    let source_texture_url = url.as_str().to_owned();
    let image = download_skin(&http_client()?, url).await?;
    store_image(app, name, &image, Some(source_texture_url))
}

pub async fn import_from_username(
    app: &tauri::AppHandle,
    name: &str,
    username: &str,
) -> Result<SkinLibraryEntry, String> {
    let username = validate_username(username)?;
    let client = http_client()?;
    let profile = lookup_player_profile(&client, &username).await?;
    if profile.id.len() != 32 || !profile.id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Mojang devolvió un UUID de perfil no válido.".into());
    }

    let session_url = format!("{SESSION_PROFILE}/{}", profile.id);
    let session_response = client
        .get(session_url)
        .send()
        .await
        .map_err(network_error)?;
    let session_profile =
        parse_json_response::<SessionProfile>(session_response, "la sesión pública de Mojang")
            .await?;
    let encoded_textures = session_profile
        .properties
        .into_iter()
        .find(|property| property.name == "textures")
        .ok_or_else(|| "El perfil del jugador no contiene texturas públicas.".to_owned())?
        .value;
    let textures_json = STANDARD
        .decode(encoded_textures)
        .map_err(|_| "Mojang devolvió datos de textura no válidos.".to_owned())?;
    let textures: TexturesProperty = serde_json::from_slice(&textures_json)
        .map_err(|error| format!("No se pudo leer la skin pública del jugador: {error}"))?;
    let skin_url = textures
        .textures
        .skin
        .ok_or_else(|| "El jugador no tiene una skin pública disponible.".to_owned())?
        .url;
    let skin_url = validate_texture_url(&skin_url)?;
    let source_texture_url = skin_url.as_str().to_owned();
    let image = download_skin(&client, skin_url).await?;
    store_image(app, name, &image, Some(source_texture_url))
}

async fn lookup_player_profile(
    client: &Client,
    username: &str,
) -> Result<MojangUserProfile, String> {
    let current_response = client
        .get(format!("{MINECRAFT_PROFILE_LOOKUP}/{username}"))
        .send()
        .await
        .map_err(network_error)?;
    if current_response.status().is_success() {
        return parse_json_response::<MojangUserProfile>(current_response, "Minecraft Services")
            .await;
    }
    let current_status = current_response.status();

    let legacy_response = client
        .get(format!("{MOJANG_PROFILE}/{username}"))
        .send()
        .await
        .map_err(network_error)?;
    if legacy_response.status().is_success() {
        return parse_json_response::<MojangUserProfile>(legacy_response, "el perfil Mojang").await;
    }
    let legacy_status = legacy_response.status();
    if current_status == reqwest::StatusCode::NOT_FOUND
        && legacy_status == reqwest::StatusCode::NOT_FOUND
    {
        return Err(format!("No se encontró el jugador «{username}»."));
    }
    Err(format!(
        "No se pudo resolver el perfil de «{username}» (Minecraft Services HTTP {}, Mojang HTTP {}).",
        current_status.as_u16(),
        legacy_status.as_u16()
    ))
}

fn store_image(
    app: &tauri::AppHandle,
    requested_name: &str,
    image: &[u8],
    source_texture_url: Option<String>,
) -> Result<SkinLibraryEntry, String> {
    let name = validate_name(requested_name)?;
    let (width, height) = validate_png(image)?;
    let _guard = library_lock()?;
    let root = library_dir(app)?;
    fs::create_dir_all(&root)
        .map_err(|error| format!("No se pudo crear la biblioteca de skins: {error}"))?;
    let mut library = read_library(&root)?;
    let id = new_id();
    let path = skin_path(&root, &id)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| format!("No se pudo guardar el archivo de skin: {error}"))?;
    if let Err(error) = file.write_all(image) {
        let cleanup_error = fs::remove_file(&path).err();
        return Err(match cleanup_error {
            Some(cleanup_error) => format!(
                "No se pudo guardar la skin: {error}; tampoco se pudo limpiar el archivo temporal: {cleanup_error}"
            ),
            None => format!("No se pudo guardar la skin: {error}"),
        });
    }

    library.skins.insert(
        0,
        SkinRecord {
            id: id.clone(),
            name: name.clone(),
            source_texture_url,
            active_texture_urls: Vec::new(),
        },
    );
    if let Err(error) = write_library(&root, &library) {
        let cleanup_error = fs::remove_file(&path).err();
        return Err(match cleanup_error {
            Some(cleanup_error) => {
                format!("{error}; tampoco se pudo limpiar la skin temporal: {cleanup_error}")
            }
            None => error,
        });
    }

    Ok(SkinLibraryEntry {
        id,
        name,
        data_base64: STANDARD.encode(image),
        width,
        height,
        active: false,
    })
}

fn decode_skin(data_base64: &str) -> Result<Vec<u8>, String> {
    if data_base64.len() > MAX_SKIN_BYTES.div_ceil(3) * 4 {
        return Err("La skin supera el tamaño máximo de 1 MB.".into());
    }
    let image = STANDARD
        .decode(data_base64)
        .map_err(|_| "El archivo de skin no es una imagen PNG válida.".to_owned())?;
    validate_png(&image)?;
    Ok(image)
}

fn validate_png(image: &[u8]) -> Result<(u32, u32), String> {
    if image.len() > MAX_SKIN_BYTES
        || image.len() < 24
        || image.get(..8) != Some(b"\x89PNG\r\n\x1a\n")
        || image.get(8..12) != Some(&[0, 0, 0, 13])
        || image.get(12..16) != Some(b"IHDR")
    {
        return Err("El archivo debe ser un PNG válido de hasta 1 MB.".into());
    }
    let width = u32::from_be_bytes(
        image[16..20]
            .try_into()
            .map_err(|_| "El PNG no contiene dimensiones válidas.".to_owned())?,
    );
    let height = u32::from_be_bytes(
        image[20..24]
            .try_into()
            .map_err(|_| "El PNG no contiene dimensiones válidas.".to_owned())?,
    );
    if width != 64 || !matches!(height, 32 | 64) {
        return Err("La skin debe medir 64 × 64 píxeles o 64 × 32 en formato heredado.".into());
    }
    Ok((width, height))
}

fn validate_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err("El nombre de la skin debe tener entre 1 y 40 caracteres.".into());
    }
    Ok(name.to_owned())
}

fn validate_username(username: &str) -> Result<String, String> {
    let username = username.trim();
    if !(3..=16).contains(&username.len())
        || !username
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err("Escribe un nombre de jugador válido (3–16 letras, números o _).".into());
    }
    Ok(username.to_owned())
}

fn validate_texture_url(source_url: &str) -> Result<Url, String> {
    let mut url = Url::parse(source_url.trim())
        .map_err(|_| "Introduce una URL HTTPS válida de una textura de Minecraft.".to_owned())?;
    if url.host_str() != Some(TEXTURES_HOST)
        || url.port().is_some()
        || !url.path().starts_with("/texture/")
        || url.username() != ""
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(format!(
            "Por seguridad, la URL debe ser una textura HTTPS de {TEXTURES_HOST}."
        ));
    }
    if url.scheme() == "http" {
        url.set_scheme("https")
            .map_err(|_| "No se pudo asegurar la conexión con la textura.".to_owned())?;
    } else if url.scheme() != "https" {
        return Err(format!(
            "Por seguridad, la URL debe ser una textura HTTPS de {TEXTURES_HOST}."
        ));
    }
    Ok(url)
}

async fn download_skin(client: &Client, url: Url) -> Result<Vec<u8>, String> {
    let response = client.get(url).send().await.map_err(network_error)?;
    if !response.status().is_success() {
        return Err(format!(
            "El servidor de texturas respondió con HTTP {}.",
            response.status().as_u16()
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_SKIN_BYTES as u64)
    {
        return Err("La skin supera el tamaño máximo de 1 MB.".into());
    }
    let mut stream = response.bytes_stream();
    let mut image = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(network_error)?;
        if image.len().saturating_add(chunk.len()) > MAX_SKIN_BYTES {
            return Err("La skin supera el tamaño máximo de 1 MB.".into());
        }
        image.extend_from_slice(&chunk);
    }
    validate_png(&image)?;
    Ok(image)
}

async fn parse_json_response<T: for<'de> Deserialize<'de>>(
    response: reqwest::Response,
    service: &str,
) -> Result<T, String> {
    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "{service} respondió con HTTP {}. Comprueba el nombre y la conexión.",
            status.as_u16()
        ));
    }
    response
        .json()
        .await
        .map_err(|error| format!("No se pudo leer la respuesta de {service}: {error}"))
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(concat!("AetherLauncher/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(20))
        .redirect(Policy::none())
        .build()
        .map_err(|error| format!("No se pudo preparar la descarga de skins: {error}"))
}

fn network_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "Se agotó el tiempo de espera al descargar la skin.".into()
    } else {
        format!("No se pudo descargar la skin: {error}")
    }
}

fn library_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|path| path.join("skins"))
        .map_err(|error| format!("No se pudo localizar la carpeta de datos: {error}"))
}

fn library_path(root: &PathBuf) -> PathBuf {
    root.join("library.json")
}

fn skin_path(root: &PathBuf, skin_id: &str) -> Result<PathBuf, String> {
    validate_id(skin_id)?;
    Ok(root.join(format!("{skin_id}.png")))
}

fn read_library(root: &PathBuf) -> Result<SkinLibrary, String> {
    match fs::read(library_path(root)) {
        Ok(contents) => serde_json::from_slice(&contents)
            .map_err(|error| format!("La biblioteca local de skins está dañada: {error}")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(SkinLibrary::default()),
        Err(error) => Err(format!("No se pudo leer la biblioteca de skins: {error}")),
    }
}

fn write_library(root: &PathBuf, library: &SkinLibrary) -> Result<(), String> {
    fs::create_dir_all(root)
        .map_err(|error| format!("No se pudo crear la biblioteca de skins: {error}"))?;
    let path = library_path(root);
    let temporary = root.join("library.json.tmp");
    let serialized = serde_json::to_vec_pretty(library)
        .map_err(|error| format!("No se pudo serializar la biblioteca de skins: {error}"))?;
    fs::write(&temporary, serialized)
        .map_err(|error| format!("No se pudo guardar la biblioteca de skins: {error}"))?;
    if path.exists() {
        fs::remove_file(&path)
            .map_err(|error| format!("No se pudo actualizar la biblioteca de skins: {error}"))?;
    }
    fs::rename(&temporary, &path)
        .map_err(|error| format!("No se pudo finalizar la biblioteca de skins: {error}"))
}

fn validate_id(skin_id: &str) -> Result<(), String> {
    if skin_id.len() != 24 || !skin_id.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return Err("El identificador de la skin no es válido.".into());
    }
    Ok(())
}

fn new_id() -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(24)
        .map(char::from)
        .collect()
}

fn library_lock() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    LIBRARY_LOCK
        .lock()
        .map_err(|_| "No se pudo bloquear la biblioteca de skins.".into())
}

#[cfg(test)]
mod tests {
    use super::{validate_name, validate_png, validate_texture_url, validate_username};

    fn png_header(width: u32, height: u32) -> Vec<u8> {
        let mut image = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        image.extend_from_slice(&width.to_be_bytes());
        image.extend_from_slice(&height.to_be_bytes());
        image
    }

    #[test]
    fn accepts_standard_and_legacy_skin_sizes() {
        assert_eq!(validate_png(&png_header(64, 64)).unwrap(), (64, 64));
        assert_eq!(validate_png(&png_header(64, 32)).unwrap(), (64, 32));
        assert!(validate_png(&png_header(128, 128)).is_err());
    }

    #[test]
    fn validates_skin_names_and_minecraft_usernames() {
        assert_eq!(validate_name("  Mi skin ").unwrap(), "Mi skin");
        assert!(validate_name("  ").is_err());
        assert!(validate_username("Player_123").is_ok());
        assert!(validate_username("bad/name").is_err());
    }

    #[test]
    fn only_allows_https_minecraft_texture_urls() {
        assert!(
            validate_texture_url("https://textures.minecraft.net/texture/0123456789abcdef").is_ok()
        );
        assert!(validate_texture_url(
            "https://textures.minecraft.net/texture/0123456789abcdef?version=1"
        )
        .is_ok());
        assert_eq!(
            validate_texture_url("http://textures.minecraft.net/texture/hash")
                .unwrap()
                .scheme(),
            "https"
        );
        assert!(validate_texture_url("https://localhost/texture/hash").is_err());
    }
}
