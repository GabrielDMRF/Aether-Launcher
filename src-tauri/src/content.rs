use crate::{instances, system::secure_store};
use futures_util::StreamExt;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::{
    io::{Cursor, Read},
    path::{Component, Path, PathBuf},
    time::Duration,
};
use tokio::fs;

const MODRINTH_API: &str = "https://api.modrinth.com/v2";
const CURSEFORGE_API: &str = "https://api.curseforge.com/v1";
const CURSEFORGE_KEY_MISSING: &str =
    "CurseForge no está configurado para esta instalación (falta CURSEFORGE_API_KEY).";
const MAX_MOD_BYTES: u64 = 512 * 1024 * 1024;
static MOD_OPERATION_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoaderVersion {
    pub loader: String,
    pub version: String,
    pub stable: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModSearchResult {
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledMod {
    pub filename: String,
    pub enabled: bool,
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledResourcePack {
    pub filename: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaNewsItem {
    pub title: String,
    pub version: String,
    pub kind: String,
    pub date: String,
    pub summary: String,
    pub content_path: String,
}

#[derive(Deserialize)]
struct JavaNewsFeed {
    entries: Vec<JavaNewsEntry>,
}

#[derive(Deserialize)]
struct JavaNewsContent {
    body: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JavaNewsEntry {
    title: String,
    version: String,
    #[serde(rename = "type")]
    kind: String,
    date: String,
    short_text: String,
    content_path: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModVersion {
    pub version_id: String,
    pub version: String,
    pub published_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModpackInstallResult {
    pub instance: instances::GameInstance,
    pub installed_files: usize,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct ManagedMod {
    source: String,
    project_id: String,
    minecraft_version: String,
    loader: Option<String>,
    #[serde(default)]
    icon_url: Option<String>,
    files: Vec<String>,
}

#[derive(Deserialize)]
struct FabricLoader {
    loader: FabricLoaderInfo,
}

#[derive(Deserialize)]
struct FabricLoaderInfo {
    version: String,
    stable: bool,
}

#[derive(Deserialize)]
struct ModrinthSearch {
    hits: Vec<ModrinthHit>,
}

#[derive(Deserialize)]
struct ModrinthHit {
    project_id: String,
    title: String,
    description: String,
    icon_url: Option<String>,
    downloads: u64,
}

#[derive(Deserialize)]
struct ModrinthVersion {
    id: String,
    version_number: String,
    date_published: String,
    files: Vec<ModrinthFile>,
    dependencies: Option<Vec<ModrinthDependency>>,
    #[serde(default)]
    loaders: Vec<String>,
}

#[derive(Deserialize)]
struct ModrinthFile {
    url: String,
    filename: String,
    primary: bool,
    size: Option<u64>,
    hashes: Option<ModrinthHashes>,
}

#[derive(Deserialize)]
struct ModrinthHashes {
    sha1: Option<String>,
}

#[derive(Deserialize)]
struct ModrinthDependency {
    project_id: Option<String>,
    dependency_type: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModrinthPackIndex {
    format_version: u32,
    game: String,
    dependencies: std::collections::HashMap<String, String>,
    files: Vec<ModrinthPackFile>,
    overrides: Option<String>,
    #[serde(rename = "client-overrides", default)]
    client_overrides: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModrinthPackFile {
    path: String,
    downloads: Vec<String>,
    file_size: u64,
    hashes: std::collections::HashMap<String, String>,
    env: Option<ModrinthPackEnvironment>,
}

#[derive(Deserialize)]
struct ModrinthPackEnvironment {
    client: Option<String>,
}

#[derive(Deserialize)]
struct CurseForgeResponse<T> {
    data: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CurseForgeSearch {
    id: u64,
    name: String,
    summary: String,
    logo: Option<CurseForgeLogo>,
    download_count: u64,
}

#[derive(Deserialize)]
struct CurseForgeLogo {
    url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CurseForgeFile {
    id: u64,
    file_name: String,
    display_name: Option<String>,
    file_date: Option<String>,
    download_url: Option<String>,
    file_length: u64,
    dependencies: Option<Vec<CurseForgeDependency>>,
    hashes: Option<Vec<CurseForgeHash>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CurseForgePackManifest {
    minecraft: CurseForgeMinecraft,
    files: Vec<CurseForgePackFile>,
    overrides: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CurseForgeMinecraft {
    version: String,
    mod_loaders: Vec<CurseForgePackLoader>,
}

#[derive(Deserialize)]
struct CurseForgePackLoader {
    id: String,
    primary: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CurseForgePackFile {
    project_id: u64,
    file_id: u64,
    required: bool,
}

#[derive(Deserialize)]
struct CurseForgeHash {
    value: String,
    algo: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CurseForgeDependency {
    mod_id: u64,
    relation_type: u32,
}

pub async fn list_loader_versions(
    loader: &str,
    minecraft_version: &str,
) -> Result<Vec<LoaderVersion>, String> {
    validate_version(minecraft_version)?;
    let client = http_client()?;
    let base = match loader {
        "fabric" => "https://meta.fabricmc.net/v2/versions/loader",
        "quilt" => "https://meta.quiltmc.org/v3/versions/loader",
        "forge" => {
            let promotions_url =
                "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
            let promotions: serde_json::Value = get_json(&client, promotions_url, None).await?;
            let promos = promotions
                .get("promos")
                .and_then(serde_json::Value::as_object)
                .ok_or_else(|| "El catálogo de Forge no contiene versiones.".to_owned())?;
            let maven = get_text(
                &client,
                "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml",
            )
            .await?;
            let prefix = format!("{minecraft_version}-");
            let mut versions = xml_values(&maven, "version")
                .into_iter()
                .filter_map(|full_version| {
                    let version = full_version.strip_prefix(&prefix)?;
                    let recommended = promos
                        .get(&format!("{minecraft_version}-recommended"))
                        .and_then(serde_json::Value::as_str)
                        .map_or(false, |value| value == version);
                    Some(LoaderVersion {
                        loader: loader.into(),
                        version: version.to_owned(),
                        stable: recommended,
                    })
                })
                .collect::<Vec<_>>();
            versions.sort_by(|left, right| {
                right
                    .stable
                    .cmp(&left.stable)
                    .then_with(|| compare_dotted_versions(&right.version, &left.version))
            });
            return Ok(versions);
        }

        "neoforge" => {
            let url =
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml";
            let body = get_text(&client, url).await?;
            let prefix = neoforge_prefix(minecraft_version);
            let versions = xml_values(&body, "version")
                .into_iter()
                .filter(|version| matches_neoforge_version(version, &prefix))
                .map(|version| LoaderVersion {
                    loader: loader.into(),
                    version,
                    stable: true,
                })
                .rev()
                .take(30)
                .collect();
            return Ok(versions);
        }
        _ => return Err("El loader seleccionado no es compatible.".into()),
    };
    let url = format!("{base}/{minecraft_version}");
    let entries: Vec<FabricLoader> = get_json(&client, &url, None).await?;
    Ok(entries
        .into_iter()
        .map(|entry| LoaderVersion {
            loader: loader.into(),
            version: entry.loader.version,
            stable: entry.loader.stable,
        })
        .collect())
}

pub async fn java_news() -> Result<Vec<JavaNewsItem>, String> {
    let client = http_client()?;
    let response = client
        .get("https://launchercontent.mojang.com/v2/javaPatchNotes.json")
        .send()
        .await
        .map_err(|error| format!("No se pudieron cargar las noticias oficiales: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Mojang rechazó la consulta de noticias: {error}"))?;
    if response
        .content_length()
        .map_or(false, |length| length > 4 * 1024 * 1024)
    {
        return Err("El catálogo oficial de noticias supera el tamaño permitido.".into());
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("No se pudo leer el catálogo de noticias: {error}"))?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("El catálogo oficial de noticias supera el tamaño permitido.".into());
    }
    let feed: JavaNewsFeed = serde_json::from_slice(&bytes)
        .map_err(|error| format!("El catálogo de noticias no es válido: {error}"))?;
    Ok(feed
        .entries
        .into_iter()
        .filter(|entry| matches!(entry.kind.as_str(), "release" | "snapshot"))
        .take(30)
        .map(|entry| JavaNewsItem {
            title: entry.title,
            version: entry.version,
            kind: entry.kind,
            date: entry.date,
            summary: entry.short_text,
            content_path: entry.content_path,
        })
        .collect())
}

pub async fn java_news_details(content_path: &str) -> Result<String, String> {
    let path = validate_java_news_content_path(content_path)?;
    let client = http_client()?;
    let response = client
        .get(format!("https://launchercontent.mojang.com/v2/{path}"))
        .send()
        .await
        .map_err(|error| format!("No se pudo cargar la noticia oficial: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Mojang rechazó la consulta de la noticia: {error}"))?;
    if response
        .content_length()
        .map_or(false, |length| length > 4 * 1024 * 1024)
    {
        return Err("La noticia oficial supera el tamaño permitido.".into());
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("No se pudo leer la noticia oficial: {error}"))?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("La noticia oficial supera el tamaño permitido.".into());
    }
    let content: JavaNewsContent = serde_json::from_slice(&bytes)
        .map_err(|error| format!("El contenido de la noticia no es válido: {error}"))?;
    Ok(content.body)
}

fn validate_java_news_content_path(content_path: &str) -> Result<&str, String> {
    let path = content_path.trim();
    if !path.starts_with("javaPatchNotes/")
        || !path.ends_with(".json")
        || path.contains("..")
        || !path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-'))
    {
        return Err("La ruta de la noticia no es válida.".into());
    }
    Ok(path)
}

pub async fn search_mods(
    source: &str,
    query: &str,
    minecraft_version: &str,
    loader: Option<&str>,
    project_type: &str,
) -> Result<Vec<ModSearchResult>, String> {
    validate_version(minecraft_version)?;
    if !matches!(project_type, "mod" | "modpack" | "resourcepack") {
        return Err("El tipo de contenido seleccionado no es válido.".into());
    }
    if source == "curseforge" && project_type == "resourcepack" {
        return Err("Los resource packs solo están disponibles en Modrinth.".into());
    }
    let query = validate_search_query(query)?;
    let client = http_client()?;
    match source {
        "modrinth" => {
            let loader_facet = loader
                .filter(|value| matches!(*value, "fabric" | "forge" | "neoforge" | "quilt"))
                .map(|value| format!("categories:{value}"));
            let mut facets = vec![
                vec![format!("project_type:{project_type}")],
                vec![format!("versions:{minecraft_version}")],
            ];
            if let Some(facet) = loader_facet {
                facets.push(vec![facet]);
            }
            let facets = serde_json::to_string(&facets)
                .map_err(|error| format!("No se pudieron preparar los filtros: {error}"))?;
            let mut request = client
                .get(format!("{MODRINTH_API}/search"))
                .query(&[("facets", facets.as_str()), ("limit", "30")]);
            request = if query.is_empty() {
                request.query(&[("index", "downloads")])
            } else {
                request.query(&[("query", query)])
            };
            let response: ModrinthSearch = request
                .send()
                .await
                .map_err(|error| format!("No se pudo buscar en Modrinth: {error}"))?
                .error_for_status()
                .map_err(|error| format!("Modrinth rechazó la búsqueda: {error}"))?
                .json()
                .await
                .map_err(|error| format!("La respuesta de Modrinth no es válida: {error}"))?;
            Ok(response
                .hits
                .into_iter()
                .map(|hit| ModSearchResult {
                    project_id: hit.project_id,
                    title: hit.title,
                    description: hit.description,
                    icon_url: hit.icon_url,
                    downloads: hit.downloads,
                    source: source.into(),
                })
                .collect())
        }
        "curseforge" => {
            let api_key =
                load_curseforge_api_key()?.ok_or_else(|| CURSEFORGE_KEY_MISSING.to_owned())?;
            let mut request = client
                .get(format!("{CURSEFORGE_API}/mods/search"))
                .header("x-api-key", api_key)
                .query(&[
                    ("gameId", "432"),
                    ("gameVersion", minecraft_version),
                    ("pageSize", "30"),
                ]);
            if !query.is_empty() {
                request = request.query(&[("searchFilter", query)]);
            }
            request =
                request.query(&[("classId", if project_type == "mod" { "6" } else { "4471" })]);
            if let Some(loader) = loader {
                let id = curseforge_loader_id(loader);
                if let Some(id) = id {
                    request = request.query(&[("modLoaderType", id)]);
                }
            }
            let response: CurseForgeResponse<Vec<CurseForgeSearch>> = request
                .send()
                .await
                .map_err(|error| format!("No se pudo buscar en CurseForge: {error}"))?
                .error_for_status()
                .map_err(|error| format!("CurseForge rechazó la búsqueda: {error}"))?
                .json()
                .await
                .map_err(|error| format!("La respuesta de CurseForge no es válida: {error}"))?;
            Ok(response
                .data
                .into_iter()
                .map(|mod_info| ModSearchResult {
                    project_id: mod_info.id.to_string(),
                    title: mod_info.name,
                    description: mod_info.summary,
                    icon_url: mod_info.logo.map(|logo| logo.url),
                    downloads: mod_info.download_count,
                    source: source.into(),
                })
                .collect())
        }
        _ => Err("El catálogo seleccionado no es compatible.".into()),
    }
}

fn validate_search_query(query: &str) -> Result<&str, String> {
    let query = query.trim();
    if (!query.is_empty() && query.len() < 2) || query.len() > 120 {
        return Err(
            "Escribe al menos 2 caracteres o deja la búsqueda vacía para ver los populares.".into(),
        );
    }
    Ok(query)
}

pub async fn list_mod_versions(
    source: &str,
    project_id: &str,
    minecraft_version: &str,
    loader: Option<&str>,
    project_type: &str,
) -> Result<Vec<ModVersion>, String> {
    validate_version(minecraft_version)?;
    if !matches!(project_type, "mod" | "resourcepack") {
        return Err("El tipo de contenido no admite selección de versiones.".into());
    }
    if project_type == "resourcepack" && source != "modrinth" {
        return Err("Los resource packs solo están disponibles en Modrinth.".into());
    }
    let client = http_client()?;
    match source {
        "modrinth" => {
            validate_project_id(project_id)?;
            let url = format!("{MODRINTH_API}/project/{project_id}/version");
            let versions: Vec<ModrinthVersion> = client
                .get(url)
                .query(&[("game_versions", format!(r#"["{minecraft_version}"]"#))])
                .send()
                .await
                .map_err(|error| {
                    format!("No se pudieron consultar las versiones del mod: {error}")
                })?
                .error_for_status()
                .map_err(|error| format!("Modrinth rechazó la consulta de versiones: {error}"))?
                .json()
                .await
                .map_err(|error| format!("La lista de versiones del mod no es válida: {error}"))?;
            let mut compatible = versions
                .into_iter()
                .filter(|version| {
                    if project_type == "resourcepack" {
                        modrinth_resource_pack_version_matches(version, None)
                    } else {
                        modrinth_version_matches(version, loader, None)
                    }
                })
                .map(|version| ModVersion {
                    version_id: version.id,
                    version: version.version_number,
                    published_at: version.date_published,
                })
                .collect::<Vec<_>>();
            compatible.sort_by(|left, right| right.published_at.cmp(&left.published_at));
            Ok(compatible)
        }
        "curseforge" => {
            let project_number = project_id
                .parse::<u64>()
                .map_err(|_| "El ID de mod de CurseForge no es válido.".to_owned())?;
            let api_key =
                load_curseforge_api_key()?.ok_or_else(|| CURSEFORGE_KEY_MISSING.to_owned())?;
            let mut request = client
                .get(format!("{CURSEFORGE_API}/mods/{project_number}/files"))
                .header("x-api-key", api_key)
                .query(&[("gameVersion", minecraft_version), ("pageSize", "50")]);
            if let Some(loader_id) = loader.and_then(curseforge_loader_id) {
                request = request.query(&[("modLoaderType", loader_id)]);
            }
            let response: CurseForgeResponse<Vec<CurseForgeFile>> = request
                .send()
                .await
                .map_err(|error| {
                    format!("No se pudieron consultar las versiones de CurseForge: {error}")
                })?
                .error_for_status()
                .map_err(|error| format!("CurseForge rechazó la consulta de versiones: {error}"))?
                .json()
                .await
                .map_err(|error| {
                    format!("La lista de versiones de CurseForge no es válida: {error}")
                })?;
            Ok(response
                .data
                .into_iter()
                .filter(|file| curseforge_file_matches(file, None))
                .map(|file| ModVersion {
                    version_id: file.id.to_string(),
                    version: file.display_name.unwrap_or(file.file_name),
                    published_at: file.file_date.unwrap_or_default(),
                })
                .collect())
        }
        _ => Err("El catálogo seleccionado no es compatible.".into()),
    }
}

pub async fn install_mod(
    app: &tauri::AppHandle,
    instance_id: &str,
    source: &str,
    project_id: &str,
    minecraft_version: &str,
    loader: Option<&str>,
    selected_version_id: Option<&str>,
    icon_url: Option<&str>,
) -> Result<String, String> {
    validate_version(minecraft_version)?;
    let _operation_guard = MOD_OPERATION_LOCK.lock().await;
    let game_directory = PathBuf::from(instances::get(app, instance_id)?.game_directory);
    let mods_directory = game_directory.join("mods");
    fs::create_dir_all(&mods_directory)
        .await
        .map_err(|error| format!("No se pudo crear la carpeta de mods: {error}"))?;
    let client = http_client()?;
    let mut files = Vec::new();
    let installed = match source {
        "modrinth" => {
            let mut visited = Vec::new();
            install_modrinth_project(
                &client,
                &mods_directory,
                project_id,
                minecraft_version,
                loader,
                selected_version_id,
                &mut visited,
                &mut files,
                0,
                false,
            )
            .await?
        }
        "curseforge" => {
            let api_key =
                load_curseforge_api_key()?.ok_or_else(|| CURSEFORGE_KEY_MISSING.to_owned())?;
            install_curseforge_project(
                &client,
                &api_key,
                &mods_directory,
                project_id,
                minecraft_version,
                loader,
                selected_version_id,
                &mut Vec::new(),
                &mut files,
                0,
                false,
            )
            .await?
        }
        _ => return Err("El catálogo seleccionado no es compatible.".into()),
    };
    let mut managed = load_managed_mods(&game_directory).await?;
    managed
        .retain(|entry| entry.source.as_str() != source || entry.project_id.as_str() != project_id);
    files.sort();
    files.dedup();
    managed.push(ManagedMod {
        source: source.to_owned(),
        project_id: project_id.to_owned(),
        minecraft_version: minecraft_version.to_owned(),
        loader: loader.map(str::to_owned),
        icon_url: icon_url.map(str::to_owned),
        files,
    });
    save_managed_mods(&game_directory, &managed).await?;
    Ok(format!("Se instalaron {installed} archivo(s) de mod."))
}

pub async fn install_resource_pack(
    app: &tauri::AppHandle,
    instance_id: &str,
    project_id: &str,
    minecraft_version: &str,
    selected_version_id: &str,
) -> Result<String, String> {
    validate_version(minecraft_version)?;
    validate_project_id(project_id)?;
    let _operation_guard = MOD_OPERATION_LOCK.lock().await;
    let game_directory = PathBuf::from(instances::get(app, instance_id)?.game_directory);
    let directory = game_directory.join("resourcepacks");
    fs::create_dir_all(&directory)
        .await
        .map_err(|error| format!("No se pudo crear la carpeta de resource packs: {error}"))?;

    let client = http_client()?;
    let versions: Vec<ModrinthVersion> = client
        .get(format!("{MODRINTH_API}/project/{project_id}/version"))
        .query(&[("game_versions", format!(r#"["{minecraft_version}"]"#))])
        .send()
        .await
        .map_err(|error| {
            format!("No se pudieron consultar las versiones del resource pack: {error}")
        })?
        .error_for_status()
        .map_err(|error| format!("Modrinth rechazó las versiones del resource pack: {error}"))?
        .json()
        .await
        .map_err(|error| {
            format!("La lista de versiones del resource pack no es válida: {error}")
        })?;
    let version = versions
        .into_iter()
        .find(|version| modrinth_resource_pack_version_matches(version, Some(selected_version_id)))
        .ok_or_else(|| {
            format!("No hay una versión compatible del resource pack para Minecraft {minecraft_version}.")
        })?;
    let file = version
        .files
        .into_iter()
        .find(|file| file.primary && file.filename.to_ascii_lowercase().ends_with(".zip"))
        .ok_or_else(|| "El resource pack no contiene un archivo ZIP principal.".to_owned())?;
    let expected_sha1 = file
        .hashes
        .as_ref()
        .and_then(|hashes| hashes.sha1.as_deref());
    let filename = file.filename.clone();
    download_catalog_file(
        &client,
        &directory,
        &file.url,
        &file.filename,
        file.size,
        expected_sha1,
        false,
        ".zip",
    )
    .await?;
    Ok(format!(
        "Resource pack instalado: {filename}. Actívalo desde las opciones de Minecraft."
    ))
}

pub async fn update_installed_mods(
    app: &tauri::AppHandle,
    instance_id: &str,
) -> Result<String, String> {
    let _operation_guard = MOD_OPERATION_LOCK.lock().await;
    let instance = instances::get(app, instance_id)?;
    let game_directory = PathBuf::from(&instance.game_directory);
    let managed = load_managed_mods(&game_directory).await?;
    if managed.is_empty() {
        return Ok("No hay mods de catálogo registrados para actualizar.".into());
    }
    let previous_files = managed
        .iter()
        .flat_map(|entry| entry.files.iter().cloned())
        .collect::<std::collections::HashSet<_>>();

    let current_loader = instance.loader.clone();
    let mut update_entries = Vec::new();
    let mut retained = Vec::new();
    for entry in managed {
        if entry.minecraft_version == instance.version_id && entry.loader == current_loader {
            update_entries.push(entry);
        } else {
            retained.push(entry);
        }
    }
    if update_entries.is_empty() {
        return Ok(
            "No hay mods registrados compatibles con la versión y el loader actuales.".into(),
        );
    }

    let client = http_client()?;
    let needs_curseforge_key = update_entries
        .iter()
        .any(|entry| entry.source == "curseforge");
    let curseforge_key = if needs_curseforge_key {
        Some(load_curseforge_api_key()?.ok_or_else(|| CURSEFORGE_KEY_MISSING.to_owned())?)
    } else {
        None
    };
    let mods_directory = game_directory.join("mods");
    fs::create_dir_all(&mods_directory)
        .await
        .map_err(|error| format!("No se pudo crear la carpeta de mods: {error}"))?;
    let mut disabled_files = std::collections::HashSet::new();
    for filename in &previous_files {
        if path_is_file(&mods_directory.join(format!("{filename}.disabled"))).await? {
            disabled_files.insert(filename.clone());
        }
    }

    let mut refreshed = Vec::new();
    for mut entry in update_entries {
        let was_disabled = entry
            .files
            .iter()
            .any(|filename| disabled_files.contains(filename));
        let mut files = Vec::new();
        match entry.source.as_str() {
            "modrinth" => {
                install_modrinth_project(
                    &client,
                    &mods_directory,
                    &entry.project_id,
                    &instance.version_id,
                    entry.loader.as_deref(),
                    None,
                    &mut Vec::new(),
                    &mut files,
                    0,
                    true,
                )
                .await?;
            }
            "curseforge" => {
                install_curseforge_project(
                    &client,
                    curseforge_key.as_deref().ok_or_else(|| {
                        "No se pudo cargar la clave API de CurseForge.".to_owned()
                    })?,
                    &mods_directory,
                    &entry.project_id,
                    &instance.version_id,
                    entry.loader.as_deref(),
                    None,
                    &mut Vec::new(),
                    &mut files,
                    0,
                    true,
                )
                .await?;
            }
            _ => return Err("El registro de mods contiene un catálogo no compatible.".into()),
        }
        files.sort();
        files.dedup();
        if was_disabled {
            for filename in &files {
                let enabled_path = mods_directory.join(filename);
                let disabled_path = mods_directory.join(format!("{filename}.disabled"));
                if path_is_file(&disabled_path).await? {
                    fs::remove_file(&disabled_path).await.map_err(|error| {
                        format!("No se pudo reemplazar el mod desactivado {filename}: {error}")
                    })?;
                }
                if path_is_file(&enabled_path).await? {
                    fs::rename(&enabled_path, &disabled_path)
                        .await
                        .map_err(|error| {
                            format!("No se pudo conservar desactivado el mod {filename}: {error}")
                        })?;
                }
            }
        }
        entry.files = files;
        refreshed.push(entry);
    }

    let refreshed_count = refreshed.len();
    let current_files = retained
        .iter()
        .chain(refreshed.iter())
        .flat_map(|entry| entry.files.iter().cloned())
        .collect::<std::collections::HashSet<_>>();
    for filename in previous_files.difference(&current_files) {
        validate_filename(filename)?;
        for obsolete_path in [
            mods_directory.join(filename),
            mods_directory.join(format!("{filename}.disabled")),
        ] {
            if path_is_file(&obsolete_path).await? {
                fs::remove_file(&obsolete_path).await.map_err(|error| {
                    format!("No se pudo retirar la versión anterior de {filename}: {error}")
                })?;
            }
        }
    }
    retained.extend(refreshed);
    save_managed_mods(&game_directory, &retained).await?;
    Ok(format!(
        "Se revisaron {} proyecto(s) y se instalaron sus versiones compatibles más recientes.",
        refreshed_count
    ))
}

async fn load_managed_mods(game_directory: &Path) -> Result<Vec<ManagedMod>, String> {
    let path = game_directory.join(".aether-managed-mods.json");
    let bytes = match fs::read(&path).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("No se pudo leer el registro de mods: {error}")),
    };
    if bytes.len() > 1024 * 1024 {
        return Err("El registro de mods instalados supera el tamaño permitido.".into());
    }
    let managed: Vec<ManagedMod> = serde_json::from_slice(&bytes)
        .map_err(|error| format!("El registro de mods instalados no es válido: {error}"))?;
    for entry in &managed {
        if !matches!(entry.source.as_str(), "modrinth" | "curseforge") {
            return Err("El registro de mods contiene un catálogo no compatible.".into());
        }
        for filename in &entry.files {
            validate_filename(filename)?;
        }
    }
    Ok(managed)
}

async fn save_managed_mods(game_directory: &Path, managed: &[ManagedMod]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(managed)
        .map_err(|error| format!("No se pudo serializar el registro de mods: {error}"))?;
    if bytes.len() > 1024 * 1024 {
        return Err("El registro de mods instalados supera el tamaño permitido.".into());
    }
    write_pack_file(
        game_directory,
        Path::new(".aether-managed-mods.json"),
        &bytes,
    )
    .await
}

pub async fn install_modpack(
    app: &tauri::AppHandle,
    instance_id: &str,
    source: &str,
    project_id: &str,
    loader: &str,
) -> Result<ModpackInstallResult, String> {
    validate_project_id(project_id)?;
    if !matches!(loader, "fabric" | "forge" | "neoforge" | "quilt") {
        return Err("Selecciona un loader compatible antes de importar el modpack.".into());
    }
    let instance = instances::get(app, instance_id)?;
    let client = http_client()?;
    if source == "curseforge" {
        return install_curseforge_modpack(app, &client, &instance, project_id, loader).await;
    }
    if source != "modrinth" {
        return Err("El catálogo seleccionado no es compatible.".into());
    }
    let versions: Vec<ModrinthVersion> = client
        .get(format!("{MODRINTH_API}/project/{project_id}/version"))
        .query(&[
            ("game_versions", format!(r#"["{}"]"#, instance.version_id)),
            ("loaders", format!(r#"["{loader}"]"#)),
        ])
        .send()
        .await
        .map_err(|error| format!("No se pudieron consultar las versiones del modpack: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Modrinth rechazó el modpack: {error}"))?
        .json()
        .await
        .map_err(|error| format!("La lista de versiones del modpack no es válida: {error}"))?;
    let version = versions
        .into_iter()
        .find(|version| {
            version.loaders.iter().any(|supported| supported == loader)
                && version.files.iter().any(|file| {
                    file.primary && file.filename.to_ascii_lowercase().ends_with(".mrpack")
                })
        })
        .ok_or_else(|| {
            format!(
                "No hay un modpack compatible con Minecraft {} y {loader}.",
                instance.version_id
            )
        })?;
    let file = version
        .files
        .into_iter()
        .find(|file| file.primary && file.filename.to_ascii_lowercase().ends_with(".mrpack"))
        .ok_or_else(|| "El modpack no contiene un archivo .mrpack principal.".to_owned())?;
    let pack_sha1 = file
        .hashes
        .as_ref()
        .and_then(|hashes| hashes.sha1.as_deref())
        .ok_or_else(|| "Modrinth no publicó el SHA-1 del archivo de modpack.".to_owned())?;
    let pack_bytes = download_catalog_bytes(
        &client,
        &file.url,
        file.size,
        Some(pack_sha1),
        512 * 1024 * 1024,
    )
    .await?;
    let (index, overrides, client_overrides) =
        read_modrinth_pack(&pack_bytes, &instance.version_id)?;
    let loader_key = match loader {
        "fabric" => "fabric-loader",
        "forge" => "forge",
        "neoforge" => "neoforge",
        "quilt" => "quilt-loader",
        _ => unreachable!(),
    };
    let required_loader_version = index
        .dependencies
        .get(loader_key)
        .ok_or_else(|| format!("El modpack no declara una dependencia de {loader}."))?;
    if instance.loader.as_deref() != Some(loader)
        || instance.loader_version.as_deref() != Some(required_loader_version.as_str())
        || instance.loader_profile_id.is_none()
    {
        crate::game::install_loader(app, instance_id, loader, required_loader_version).await?;
    }

    let total_size = index
        .files
        .iter()
        .filter(|file| {
            file.env.as_ref().and_then(|env| env.client.as_deref()) != Some("unsupported")
        })
        .map(|file| file.file_size)
        .fold(0_u64, u64::saturating_add);
    if total_size > 8 * 1024 * 1024 * 1024 {
        return Err("El modpack supera el límite total de descarga de 8 GB.".into());
    }
    let game_directory = PathBuf::from(&instance.game_directory);
    let mut installed = 0;
    for file in index.files {
        if file.env.as_ref().and_then(|env| env.client.as_deref()) == Some("unsupported") {
            continue;
        }
        if file.file_size > MAX_MOD_BYTES || file.downloads.is_empty() {
            return Err(format!(
                "El modpack contiene un archivo no compatible: {}.",
                file.path
            ));
        }
        let relative = validate_pack_path(&file.path)?;
        let sha1 = file
            .hashes
            .get("sha1")
            .ok_or_else(|| format!("Falta el SHA-1 del archivo {}.", file.path))?;
        let mut last_error = "No se pudo descargar un archivo del modpack.".to_owned();
        let mut downloaded = false;
        for url in &file.downloads {
            match download_catalog_bytes(
                &client,
                url,
                Some(file.file_size),
                Some(sha1),
                MAX_MOD_BYTES as usize,
            )
            .await
            {
                Ok(bytes) => {
                    write_pack_file(&game_directory, &relative, &bytes).await?;
                    downloaded = true;
                    break;
                }
                Err(error) => last_error = error,
            }
        }
        if !downloaded {
            return Err(format!("{} ({})", last_error, file.path));
        }
        installed += 1;
    }
    let overrides_root = game_directory.clone();
    let overrides_pack = pack_bytes.clone();
    let overrides_prefix = overrides;
    tokio::task::spawn_blocking(move || {
        extract_pack_overrides(&overrides_pack, &overrides_root, &overrides_prefix)
    })
    .await
    .map_err(|error| format!("Falló la extracción de overrides: {error}"))??;
    let client_overrides_root = game_directory.clone();
    let client_overrides_pack = pack_bytes;
    tokio::task::spawn_blocking(move || {
        extract_pack_overrides(
            &client_overrides_pack,
            &client_overrides_root,
            &client_overrides,
        )
    })
    .await
    .map_err(|error| format!("Falló la extracción de overrides del cliente: {error}"))??;
    let updated = instances::get(app, instance_id)?;
    Ok(ModpackInstallResult {
        instance: updated,
        installed_files: installed,
    })
}

async fn install_curseforge_modpack(
    app: &tauri::AppHandle,
    client: &Client,
    instance: &instances::GameInstance,
    project_id: &str,
    selected_loader: &str,
) -> Result<ModpackInstallResult, String> {
    let api_key = load_curseforge_api_key()?.ok_or_else(|| CURSEFORGE_KEY_MISSING.to_owned())?;
    let mut request = client
        .get(format!("{CURSEFORGE_API}/mods/{project_id}/files"))
        .header("x-api-key", &api_key)
        .query(&[
            ("gameVersion", instance.version_id.as_str()),
            ("pageSize", "50"),
        ]);
    if let Some(loader_id) = curseforge_loader_id(selected_loader) {
        request = request.query(&[("modLoaderType", loader_id)]);
    }
    let response: CurseForgeResponse<Vec<CurseForgeFile>> = request
        .send()
        .await
        .map_err(|error| format!("No se pudieron consultar los archivos del modpack: {error}"))?
        .error_for_status()
        .map_err(|error| format!("CurseForge rechazó los archivos del modpack: {error}"))?
        .json()
        .await
        .map_err(|error| format!("La lista de archivos del modpack no es válida: {error}"))?;
    let pack_file = response
        .data
        .into_iter()
        .find(|file| {
            file.file_name.to_ascii_lowercase().ends_with(".zip")
                && file.download_url.is_some()
                && file.file_length <= 512 * 1024 * 1024
        })
        .ok_or_else(|| {
            "CurseForge no ofrece un archivo ZIP descargable para este modpack.".to_owned()
        })?;
    let pack_url = pack_file
        .download_url
        .as_deref()
        .ok_or_else(|| "CurseForge no ofrece un enlace directo para este modpack.".to_owned())?;
    let pack_sha1 = pack_file
        .hashes
        .as_ref()
        .and_then(|hashes| hashes.iter().find(|hash| hash.algo == 1))
        .map(|hash| hash.value.as_str())
        .ok_or_else(|| "CurseForge no publicó el SHA-1 del modpack.".to_owned())?;
    let pack_bytes = download_catalog_bytes(
        client,
        pack_url,
        Some(pack_file.file_length),
        Some(pack_sha1),
        512 * 1024 * 1024,
    )
    .await?;
    let manifest = read_curseforge_manifest(&pack_bytes, &instance.version_id)?;
    if manifest.files.len() > 5000 {
        return Err("El modpack supera el límite de 5.000 dependencias.".into());
    }
    let (pack_loader, pack_loader_version) =
        parse_curseforge_loader(&manifest.minecraft.mod_loaders, selected_loader)?;
    if instance.loader.as_deref() != Some(pack_loader)
        || instance.loader_version.as_deref() != Some(pack_loader_version)
        || instance.loader_profile_id.is_none()
    {
        crate::game::install_loader(app, &instance.id, pack_loader, pack_loader_version).await?;
    }

    let mods_directory = PathBuf::from(&instance.game_directory).join("mods");
    fs::create_dir_all(&mods_directory)
        .await
        .map_err(|error| format!("No se pudo crear la carpeta de mods: {error}"))?;
    let mut total_size = 0_u64;
    let mut installed = 0_usize;
    for dependency in manifest.files.into_iter().filter(|file| file.required) {
        let response: CurseForgeResponse<CurseForgeFile> = client
            .get(format!(
                "{CURSEFORGE_API}/mods/{}/files/{}",
                dependency.project_id, dependency.file_id
            ))
            .header("x-api-key", &api_key)
            .send()
            .await
            .map_err(|error| format!("No se pudo consultar un mod requerido: {error}"))?
            .error_for_status()
            .map_err(|error| format!("CurseForge rechazó un mod requerido: {error}"))?
            .json()
            .await
            .map_err(|error| format!("La respuesta de un mod requerido no es válida: {error}"))?;
        let file = response.data;
        if file.file_length > MAX_MOD_BYTES {
            return Err(format!(
                "El mod {} supera el límite permitido.",
                file.file_name
            ));
        }
        total_size = total_size.saturating_add(file.file_length);
        if total_size > 8 * 1024 * 1024 * 1024 {
            return Err("El modpack supera el límite total de descarga de 8 GB.".into());
        }
        validate_filename(&file.file_name)?;
        let url = file.download_url.as_deref().ok_or_else(|| {
            format!(
                "CurseForge no ofrece un enlace directo para {}.",
                file.file_name
            )
        })?;
        let sha1 = file
            .hashes
            .as_ref()
            .and_then(|hashes| hashes.iter().find(|hash| hash.algo == 1))
            .map(|hash| hash.value.as_str())
            .ok_or_else(|| format!("CurseForge no publicó el SHA-1 de {}.", file.file_name))?;
        let bytes = download_catalog_bytes(
            client,
            url,
            Some(file.file_length),
            Some(sha1),
            MAX_MOD_BYTES as usize,
        )
        .await?;
        write_pack_file(&mods_directory, Path::new(&file.file_name), &bytes).await?;
        installed += 1;
    }
    let override_root = PathBuf::from(&instance.game_directory);
    let override_pack = pack_bytes;
    let override_prefix = manifest.overrides;
    tokio::task::spawn_blocking(move || {
        extract_pack_overrides(&override_pack, &override_root, &override_prefix)
    })
    .await
    .map_err(|error| format!("Falló la extracción de overrides de CurseForge: {error}"))??;
    Ok(ModpackInstallResult {
        instance: instances::get(app, &instance.id)?,
        installed_files: installed,
    })
}

pub async fn list_installed_mods(
    app: &tauri::AppHandle,
    instance_id: &str,
) -> Result<Vec<InstalledMod>, String> {
    let game_directory = PathBuf::from(instances::get(app, instance_id)?.game_directory);
    let directory = game_directory.join("mods");
    let managed = load_managed_mods(&game_directory).await?;
    let mut files = match fs::read_dir(&directory).await {
        Ok(files) => files,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("No se pudo leer la carpeta de mods: {error}")),
    };
    let mut names = Vec::new();
    while let Some(entry) = files
        .next_entry()
        .await
        .map_err(|error| format!("No se pudo enumerar los mods: {error}"))?
    {
        if entry
            .file_type()
            .await
            .map_err(|error| format!("No se pudo revisar un mod: {error}"))?
            .is_file()
        {
            let actual_name = entry.file_name().to_string_lossy().into_owned();
            if let Some(mut installed_mod) = installed_mod_from_filename(&actual_name) {
                installed_mod.icon_url = managed
                    .iter()
                    .find(|entry| {
                        entry
                            .files
                            .iter()
                            .any(|file| file == &installed_mod.filename)
                    })
                    .and_then(|entry| entry.icon_url.clone());
                names.push(installed_mod);
            }
        }
    }
    names.sort_by(|left, right| left.filename.cmp(&right.filename));
    Ok(names)
}

pub async fn list_installed_resource_packs(
    app: &tauri::AppHandle,
    instance_id: &str,
) -> Result<Vec<InstalledResourcePack>, String> {
    let directory =
        PathBuf::from(instances::get(app, instance_id)?.game_directory).join("resourcepacks");
    let mut files = match fs::read_dir(&directory).await {
        Ok(files) => files,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(format!(
                "No se pudo leer la carpeta de resource packs: {error}"
            ))
        }
    };
    let mut packs = Vec::new();
    while let Some(entry) = files
        .next_entry()
        .await
        .map_err(|error| format!("No se pudieron enumerar los resource packs: {error}"))?
    {
        if entry
            .file_type()
            .await
            .map_err(|error| format!("No se pudo revisar un resource pack: {error}"))?
            .is_file()
        {
            let filename = entry.file_name().to_string_lossy().into_owned();
            if validate_resource_pack_filename(&filename).is_ok() {
                packs.push(InstalledResourcePack { filename });
            }
        }
    }
    packs.sort_by(|left, right| left.filename.cmp(&right.filename));
    Ok(packs)
}

pub async fn remove_resource_pack(
    app: &tauri::AppHandle,
    instance_id: &str,
    filename: &str,
) -> Result<(), String> {
    validate_resource_pack_filename(filename)?;
    let _operation_guard = MOD_OPERATION_LOCK.lock().await;
    let directory =
        PathBuf::from(instances::get(app, instance_id)?.game_directory).join("resourcepacks");
    fs::remove_file(directory.join(filename))
        .await
        .map_err(|error| format!("No se pudo quitar el resource pack {filename}: {error}"))
}

pub async fn set_mod_enabled(
    app: &tauri::AppHandle,
    instance_id: &str,
    filename: &str,
    enabled: bool,
) -> Result<(), String> {
    validate_filename(filename)?;
    let _operation_guard = MOD_OPERATION_LOCK.lock().await;
    let directory = PathBuf::from(instances::get(app, instance_id)?.game_directory).join("mods");
    let enabled_path = directory.join(filename);
    let disabled_path = directory.join(format!("{filename}.disabled"));
    let (source, destination) = if enabled {
        (&disabled_path, &enabled_path)
    } else {
        (&enabled_path, &disabled_path)
    };
    if path_is_file(destination).await? {
        if !path_is_file(source).await? {
            return Ok(());
        }
        return Err(format!(
            "Ya existe un archivo que impide cambiar el estado de {filename}."
        ));
    }
    if !path_is_file(source).await? {
        return Err(format!("No se encontró el archivo del mod {filename}."));
    }
    fs::rename(source, destination)
        .await
        .map_err(|error| format!("No se pudo cambiar el estado de {filename}: {error}"))
}

pub async fn remove_mod(
    app: &tauri::AppHandle,
    instance_id: &str,
    filename: &str,
) -> Result<(), String> {
    validate_filename(filename)?;
    let _operation_guard = MOD_OPERATION_LOCK.lock().await;
    let game_directory = PathBuf::from(instances::get(app, instance_id)?.game_directory);
    let directory = game_directory.join("mods");
    let path = if path_is_file(&directory.join(filename)).await? {
        directory.join(filename)
    } else {
        directory.join(format!("{filename}.disabled"))
    };
    fs::remove_file(path)
        .await
        .map_err(|error| format!("No se pudo quitar el mod {filename}: {error}"))?;
    let mut managed = load_managed_mods(&game_directory).await?;
    managed.retain(|entry| {
        !entry
            .files
            .iter()
            .any(|managed_file| managed_file.as_str() == filename)
    });
    save_managed_mods(&game_directory, &managed).await
}

fn installed_mod_from_filename(actual_name: &str) -> Option<InstalledMod> {
    let lowercase = actual_name.to_ascii_lowercase();
    if lowercase.ends_with(".jar.disabled") {
        let filename = actual_name.get(..actual_name.len().checked_sub(".disabled".len())?)?;
        return Some(InstalledMod {
            filename: filename.to_owned(),
            enabled: false,
            icon_url: None,
        });
    }
    if lowercase.ends_with(".jar") {
        return Some(InstalledMod {
            filename: actual_name.to_owned(),
            enabled: true,
            icon_url: None,
        });
    }
    None
}

async fn path_is_file(path: &Path) -> Result<bool, String> {
    match fs::metadata(path).await {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!(
            "No se pudo revisar el archivo {}: {error}",
            path.display()
        )),
    }
}

fn load_curseforge_api_key() -> Result<Option<String>, String> {
    if let Some(key) = std::env::var_os("CURSEFORGE_API_KEY") {
        let key = key
            .into_string()
            .map_err(|_| "La variable CURSEFORGE_API_KEY tiene un formato no válido.".to_owned())?;
        if !key.trim().is_empty() {
            return resolve_curseforge_api_key(Some(&key), None);
        }
    }
    resolve_curseforge_api_key(None, secure_store::load_curseforge_key()?)
}

fn resolve_curseforge_api_key(
    environment_key: Option<&str>,
    stored_key: Option<String>,
) -> Result<Option<String>, String> {
    let key = environment_key
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
        .or(stored_key);
    if let Some(key) = key {
        if key.len() < 20 || key.len() > 512 || key.bytes().any(|byte| byte.is_ascii_control()) {
            return Err("La clave de CurseForge tiene un formato no válido.".into());
        }
        Ok(Some(key))
    } else {
        Ok(None)
    }
}

fn read_modrinth_pack(
    bytes: &[u8],
    expected_minecraft_version: &str,
) -> Result<(ModrinthPackIndex, String, String), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| format!("El archivo .mrpack está dañado: {error}"))?;
    let mut index_file = archive
        .by_name("modrinth.index.json")
        .map_err(|error| format!("El paquete no contiene modrinth.index.json: {error}"))?;
    if index_file.size() > 10 * 1024 * 1024 {
        return Err("El índice del modpack supera el tamaño permitido.".into());
    }
    let mut index_bytes = Vec::new();
    index_file
        .read_to_end(&mut index_bytes)
        .map_err(|error| format!("No se pudo leer el índice del modpack: {error}"))?;
    drop(index_file);
    let index: ModrinthPackIndex = serde_json::from_slice(&index_bytes)
        .map_err(|error| format!("El índice del modpack no es válido: {error}"))?;
    if index.format_version != 1 || index.game != "minecraft" {
        return Err("El formato del modpack no es compatible.".into());
    }
    if index.dependencies.get("minecraft").map(String::as_str) != Some(expected_minecraft_version) {
        return Err(format!(
            "El modpack requiere Minecraft {}, pero la instancia usa {}.",
            index
                .dependencies
                .get("minecraft")
                .map(String::as_str)
                .unwrap_or("desconocido"),
            expected_minecraft_version
        ));
    }
    if index.files.len() > 5000 {
        return Err("El modpack excede el límite de 5.000 archivos.".into());
    }
    let overrides = index
        .overrides
        .clone()
        .unwrap_or_else(|| "overrides".into());
    let client_overrides = index
        .client_overrides
        .clone()
        .unwrap_or_else(|| "client-overrides".into());
    validate_pack_path(&overrides)?;
    validate_pack_path(&client_overrides)?;
    Ok((index, overrides, client_overrides))
}

async fn download_catalog_bytes(
    client: &Client,
    url: &str,
    expected_size: Option<u64>,
    expected_sha1: Option<&str>,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let url = Url::parse(url).map_err(|error| format!("URL de descarga no válida: {error}"))?;
    if url.scheme() != "https" {
        return Err("Se rechazó un enlace de descarga no seguro.".into());
    }
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Falló la descarga del archivo: {error}"))?
        .error_for_status()
        .map_err(|error| format!("El servidor rechazó la descarga: {error}"))?;
    if response.url().scheme() != "https" {
        return Err("Se rechazó una redirección no segura al descargar el archivo.".into());
    }
    if response
        .content_length()
        .map_or(false, |size| size > max_bytes as u64)
    {
        return Err("El archivo excede el límite de tamaño.".into());
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| format!("No se pudo leer el archivo: {error}"))?;
        if bytes.len().saturating_add(chunk.len()) > max_bytes {
            return Err("El archivo excede el límite de tamaño.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if expected_size.map_or(false, |size| size != bytes.len() as u64) {
        return Err("El tamaño del archivo descargado no coincide con el catálogo.".into());
    }
    if let Some(expected_sha1) = expected_sha1 {
        verify_sha1(&bytes, expected_sha1)?;
    }
    Ok(bytes)
}

fn validate_pack_path(value: &str) -> Result<PathBuf, String> {
    let path = Path::new(value);
    if value.is_empty()
        || path.is_absolute()
        || value
            .chars()
            .any(|character| matches!(character, '\\' | ':'))
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(format!("El modpack contiene una ruta no segura: {value}"));
    }
    Ok(path.to_owned())
}

async fn write_pack_file(root: &Path, relative_path: &Path, bytes: &[u8]) -> Result<(), String> {
    let destination = root.join(relative_path);
    let parent = destination
        .parent()
        .ok_or_else(|| "No se pudo resolver el directorio del archivo.".to_owned())?;
    fs::create_dir_all(parent)
        .await
        .map_err(|error| format!("No se pudo crear la carpeta de destino: {error}"))?;
    match fs::read(&destination).await {
        Ok(existing) if sha1_bytes(&existing) == sha1_bytes(bytes) => return Ok(()),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("No se pudo revisar el archivo existente: {error}")),
    }
    let temporary = destination.with_extension("aether-part");
    let backup = destination.with_extension(format!("aether-backup-{}", std::process::id()));
    fs::write(&temporary, bytes)
        .await
        .map_err(|error| format!("No se pudo escribir el archivo: {error}"))?;
    let had_previous = match fs::rename(&destination, &backup).await {
        Ok(()) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => {
            let _ = fs::remove_file(&temporary).await;
            return Err(format!(
                "No se pudo preparar la actualización del archivo: {error}"
            ));
        }
    };
    if let Err(error) = fs::rename(&temporary, &destination).await {
        if had_previous {
            let _ = fs::rename(&backup, &destination).await;
        }
        let _ = fs::remove_file(&temporary).await;
        return Err(format!("No se pudo finalizar el archivo: {error}"));
    }
    if had_previous {
        fs::remove_file(&backup)
            .await
            .map_err(|error| format!("No se pudo limpiar el respaldo del archivo: {error}"))?;
    }
    Ok(())
}

fn extract_pack_overrides(pack: &[u8], game_directory: &Path, prefix: &str) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(pack))
        .map_err(|error| format!("El archivo de modpack está dañado: {error}"))?;
    if archive.len() > 100_000 {
        return Err("El modpack contiene demasiadas entradas comprimidas.".into());
    }
    let prefix = format!("{}/", prefix.trim_end_matches('/'));
    let mut total_uncompressed = 0_u64;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("No se pudo leer un override del modpack: {error}"))?;
        if entry.is_dir() {
            continue;
        }
        total_uncompressed = total_uncompressed.saturating_add(entry.size());
        if entry.size() > 128 * 1024 * 1024 || total_uncompressed > 2 * 1024 * 1024 * 1024 {
            return Err("Los overrides del modpack exceden los límites de extracción.".into());
        }
        let archived_path = entry
            .enclosed_name()
            .ok_or_else(|| "El modpack contiene una ruta comprimida no segura.".to_owned())?
            .to_string_lossy()
            .replace('\\', "/");
        let Some(relative) = archived_path.strip_prefix(&prefix) else {
            continue;
        };
        let relative = validate_pack_path(relative)?;
        let destination = game_directory.join(relative);
        let parent = destination
            .parent()
            .ok_or_else(|| "No se pudo resolver la carpeta de un override.".to_owned())?;
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("No se pudo crear una carpeta de override: {error}"))?;
        let mut contents = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut contents)
            .map_err(|error| format!("No se pudo extraer un override: {error}"))?;
        std::fs::write(&destination, contents)
            .map_err(|error| format!("No se pudo guardar un override: {error}"))?;
    }
    Ok(())
}

fn read_curseforge_manifest(
    pack: &[u8],
    expected_minecraft_version: &str,
) -> Result<CurseForgePackManifest, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(pack))
        .map_err(|error| format!("El archivo ZIP del modpack está dañado: {error}"))?;
    let mut manifest_file = archive
        .by_name("manifest.json")
        .map_err(|error| format!("El paquete no contiene manifest.json: {error}"))?;
    if manifest_file.size() > 10 * 1024 * 1024 {
        return Err("El manifiesto del modpack supera el tamaño permitido.".into());
    }
    let mut bytes = Vec::new();
    manifest_file
        .read_to_end(&mut bytes)
        .map_err(|error| format!("No se pudo leer el manifiesto del modpack: {error}"))?;
    drop(manifest_file);
    let manifest: CurseForgePackManifest = serde_json::from_slice(&bytes)
        .map_err(|error| format!("El manifiesto de CurseForge no es válido: {error}"))?;
    if manifest.minecraft.version != expected_minecraft_version {
        return Err(format!(
            "El modpack requiere Minecraft {}, pero la instancia usa {}.",
            manifest.minecraft.version, expected_minecraft_version
        ));
    }
    validate_pack_path(&manifest.overrides)?;
    Ok(manifest)
}

fn parse_curseforge_loader<'a>(
    loaders: &'a [CurseForgePackLoader],
    selected_loader: &str,
) -> Result<(&'a str, &'a str), String> {
    let loader = loaders
        .iter()
        .find(|loader| loader.primary)
        .or_else(|| loaders.first())
        .ok_or_else(|| "El modpack no declara un loader de Minecraft.".to_owned())?;
    let (name, version) = loader
        .id
        .split_once('-')
        .ok_or_else(|| "El ID de loader del modpack no es válido.".to_owned())?;
    if name != selected_loader || version.is_empty() || !valid_loader_version(version) {
        return Err(format!(
            "El modpack requiere {name} {version}, no el loader {selected_loader} seleccionado."
        ));
    }
    Ok((name, version))
}

fn valid_loader_version(version: &str) -> bool {
    !version.is_empty()
        && version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+'))
}

async fn install_modrinth_project(
    client: &Client,
    mods_directory: &PathBuf,
    project_id: &str,
    game_version: &str,
    loader: Option<&str>,
    selected_version_id: Option<&str>,
    visited: &mut Vec<String>,
    installed_files: &mut Vec<String>,
    depth: usize,
    replace_existing: bool,
) -> Result<usize, String> {
    validate_project_id(project_id)?;
    if depth > 16 || visited.iter().any(|id| id == project_id) {
        return Ok(0);
    }
    visited.push(project_id.to_owned());
    let url = format!("{MODRINTH_API}/project/{project_id}/version");
    let versions: Vec<ModrinthVersion> = client
        .get(url)
        .query(&[("game_versions", format!(r#"["{game_version}"]"#))])
        .send()
        .await
        .map_err(|error| format!("No se pudo consultar la versión de {project_id}: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Modrinth rechazó la versión de {project_id}: {error}"))?
        .json()
        .await
        .map_err(|error| format!("La versión de {project_id} no es válida: {error}"))?;
    let compatible = versions
        .into_iter()
        .find(|version| modrinth_version_matches(version, loader, selected_version_id));
    let version = compatible.ok_or_else(|| {
        format!("No hay una versión compatible de {project_id} para Minecraft {game_version}.")
    })?;
    let dependencies = version.dependencies.unwrap_or_default();
    let file = version
        .files
        .into_iter()
        .find(|file| file.primary && file.filename.to_ascii_lowercase().ends_with(".jar"))
        .ok_or_else(|| "El mod no contiene un archivo principal instalable.".to_owned())?;
    let mut count = 1;
    let expected_sha1 = file.hashes.and_then(|hashes| hashes.sha1);
    download_mod_file(
        client,
        mods_directory,
        &file.url,
        &file.filename,
        file.size,
        expected_sha1.as_deref(),
        replace_existing,
    )
    .await?;
    installed_files.push(file.filename);
    for dependency in dependencies
        .into_iter()
        .filter(|dependency| dependency.dependency_type == "required")
    {
        if let Some(id) = dependency.project_id {
            count += Box::pin(install_modrinth_project(
                client,
                mods_directory,
                &id,
                game_version,
                loader,
                None,
                visited,
                installed_files,
                depth + 1,
                replace_existing,
            ))
            .await?;
        }
    }
    Ok(count)
}

async fn install_curseforge_project(
    client: &Client,
    api_key: &str,
    mods_directory: &PathBuf,
    project_id: &str,
    game_version: &str,
    loader: Option<&str>,
    selected_version_id: Option<&str>,
    visited: &mut Vec<String>,
    installed_files: &mut Vec<String>,
    depth: usize,
    replace_existing: bool,
) -> Result<usize, String> {
    let project_number = project_id
        .parse::<u64>()
        .map_err(|_| "El ID de mod de CurseForge no es válido.".to_owned())?;
    if depth > 16 || visited.contains(&project_id.to_owned()) {
        return Ok(0);
    }
    visited.push(project_id.to_owned());
    let mut request = client
        .get(format!("{CURSEFORGE_API}/mods/{project_number}/files"))
        .header("x-api-key", api_key)
        .query(&[("gameVersion", game_version), ("pageSize", "50")]);
    if let Some(loader_id) = loader.and_then(curseforge_loader_id) {
        request = request.query(&[("modLoaderType", loader_id)]);
    }
    let response: CurseForgeResponse<Vec<CurseForgeFile>> = request
        .send()
        .await
        .map_err(|error| format!("No se pudo consultar los archivos de CurseForge: {error}"))?
        .error_for_status()
        .map_err(|error| format!("CurseForge rechazó los archivos del mod: {error}"))?
        .json()
        .await
        .map_err(|error| format!("La respuesta de CurseForge no es válida: {error}"))?;
    let selected_file_id = selected_version_id
        .map(|value| {
            value
                .parse::<u64>()
                .map_err(|_| "La versión seleccionada de CurseForge no es válida.".to_owned())
        })
        .transpose()?;
    let file = response
        .data
        .into_iter()
        .find(|file| curseforge_file_matches(file, selected_file_id))
        .ok_or_else(|| format!("No hay un archivo compatible para {project_id}."))?;
    let download_url = file.download_url.as_deref().ok_or_else(|| {
        "CurseForge no proporciona un enlace de descarga para este archivo.".to_owned()
    })?;
    let expected_sha1 = file
        .hashes
        .as_ref()
        .and_then(|hashes| hashes.iter().find(|hash| hash.algo == 1))
        .map(|hash| hash.value.as_str());
    download_mod_file(
        client,
        mods_directory,
        download_url,
        &file.file_name,
        Some(file.file_length),
        expected_sha1,
        replace_existing,
    )
    .await?;
    installed_files.push(file.file_name);
    let mut count = 1;
    for dependency in file
        .dependencies
        .unwrap_or_default()
        .into_iter()
        .filter(|dependency| dependency.relation_type == 3)
    {
        count += Box::pin(install_curseforge_project(
            client,
            api_key,
            mods_directory,
            &dependency.mod_id.to_string(),
            game_version,
            loader,
            None,
            visited,
            installed_files,
            depth + 1,
            replace_existing,
        ))
        .await?;
    }
    Ok(count)
}

fn curseforge_loader_id(loader: &str) -> Option<&'static str> {
    match loader {
        "forge" => Some("1"),
        "fabric" => Some("4"),
        "quilt" => Some("5"),
        "neoforge" => Some("6"),
        _ => None,
    }
}

async fn download_mod_file(
    client: &Client,
    mods_directory: &PathBuf,
    url: &str,
    filename: &str,
    expected_size: Option<u64>,
    expected_sha1: Option<&str>,
    replace_existing: bool,
) -> Result<(), String> {
    download_catalog_file(
        client,
        mods_directory,
        url,
        filename,
        expected_size,
        expected_sha1,
        replace_existing,
        ".jar",
    )
    .await
}

async fn download_catalog_file(
    client: &Client,
    target_directory: &Path,
    url: &str,
    filename: &str,
    expected_size: Option<u64>,
    expected_sha1: Option<&str>,
    replace_existing: bool,
    expected_extension: &str,
) -> Result<(), String> {
    validate_catalog_filename(filename, expected_extension)?;
    let parsed = Url::parse(url).map_err(|error| format!("URL de descarga no válida: {error}"))?;
    if parsed.scheme() != "https" {
        return Err("Se rechazó un enlace de descarga no seguro.".into());
    }
    let response = client
        .get(parsed)
        .send()
        .await
        .map_err(|error| format!("Falló la descarga del archivo: {error}"))?
        .error_for_status()
        .map_err(|error| format!("El servidor rechazó la descarga del archivo: {error}"))?;
    if response.url().scheme() != "https" {
        return Err("Se rechazó una redirección no segura al descargar el archivo.".into());
    }
    if let Some(length) = response.content_length() {
        if length > MAX_MOD_BYTES {
            return Err("El archivo supera el límite de 512 MB.".into());
        }
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| format!("No se pudo leer el archivo: {error}"))?;
        if bytes.len() as u64 + chunk.len() as u64 > MAX_MOD_BYTES {
            return Err("El archivo supera el límite de 512 MB.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if expected_size.map_or(false, |size| size != bytes.len() as u64) {
        return Err("El archivo descargado tiene un tamaño inesperado.".into());
    }
    if let Some(expected) = expected_sha1 {
        verify_sha1(&bytes, expected).map_err(|error| format!("{error} ({filename})."))?;
    }
    let destination = target_directory.join(filename);
    if !replace_existing {
        match fs::read(&destination).await {
            Ok(existing) if sha1_bytes(&existing) == sha1_bytes(&bytes) => return Ok(()),
            Ok(_) => {
                return Err(format!(
                    "Ya existe un archivo distinto llamado {filename}; no se sobrescribió."
                ))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "No se pudo comprobar si {filename} ya está instalado: {error}"
                ))
            }
        }
    }
    write_pack_file(target_directory, Path::new(filename), &bytes).await
}

fn version_matches_loader(version: &ModrinthVersion, loader: &str) -> bool {
    version.loaders.iter().any(|supported| supported == loader)
}

fn modrinth_version_matches(
    version: &ModrinthVersion,
    loader: Option<&str>,
    selected_version_id: Option<&str>,
) -> bool {
    version
        .files
        .iter()
        .any(|file| file.primary && file.filename.to_ascii_lowercase().ends_with(".jar"))
        && loader.map_or(true, |expected| version_matches_loader(version, expected))
        && selected_version_id.map_or(true, |expected| version.id == expected)
}

fn modrinth_resource_pack_version_matches(
    version: &ModrinthVersion,
    selected_version_id: Option<&str>,
) -> bool {
    version.files.iter().any(|file| {
        file.primary
            && file.filename.to_ascii_lowercase().ends_with(".zip")
            && file.size.map_or(true, |size| size <= MAX_MOD_BYTES)
    }) && selected_version_id.map_or(true, |expected| version.id == expected)
}

fn curseforge_file_matches(file: &CurseForgeFile, selected_file_id: Option<u64>) -> bool {
    file.download_url.is_some()
        && file.file_name.to_ascii_lowercase().ends_with(".jar")
        && file.file_length <= MAX_MOD_BYTES
        && selected_file_id.map_or(true, |expected| file.id == expected)
}

async fn get_json<T: for<'de> Deserialize<'de>>(
    client: &Client,
    url: &str,
    api_key: Option<&str>,
) -> Result<T, String> {
    let mut request = client.get(url);
    if let Some(key) = api_key {
        request = request.header("x-api-key", key);
    }
    request
        .send()
        .await
        .map_err(|error| format!("No se pudo consultar el catálogo: {error}"))?
        .error_for_status()
        .map_err(|error| format!("El catálogo rechazó la consulta: {error}"))?
        .json()
        .await
        .map_err(|error| format!("La respuesta del catálogo no es válida: {error}"))
}

async fn get_text(client: &Client, url: &str) -> Result<String, String> {
    client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("No se pudo consultar el catálogo de NeoForge: {error}"))?
        .error_for_status()
        .map_err(|error| format!("NeoForge rechazó la consulta: {error}"))?
        .text()
        .await
        .map_err(|error| format!("La respuesta de NeoForge no es válida: {error}"))
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(concat!("AetherLauncher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|error| format!("No se pudo inicializar la conexión al catálogo: {error}"))
}

fn validate_version(version: &str) -> Result<(), String> {
    if version.is_empty()
        || !version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err("La versión de Minecraft no es válida.".into());
    }
    Ok(())
}

fn validate_project_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err("El identificador del proyecto no es válido.".into());
    }
    Ok(())
}

fn sha1_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha1::digest(bytes))
}

fn validate_filename(filename: &str) -> Result<(), String> {
    validate_catalog_filename(filename, ".jar")
}

fn validate_resource_pack_filename(filename: &str) -> Result<(), String> {
    validate_catalog_filename(filename, ".zip")
}

fn validate_catalog_filename(filename: &str, extension: &str) -> Result<(), String> {
    if filename.is_empty()
        || filename.len() > 180
        || filename
            .chars()
            .any(|character| matches!(character, '/' | '\\' | ':'))
        || filename == "."
        || filename == ".."
        || !filename.to_ascii_lowercase().ends_with(extension)
    {
        return Err("El catálogo proporcionó un nombre de archivo no válido.".into());
    }
    Ok(())
}

fn verify_sha1(bytes: &[u8], expected: &str) -> Result<(), String> {
    if expected.len() != 40 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("El catálogo proporcionó un hash SHA-1 no válido.".into());
    }
    let actual = format!("{:x}", Sha1::digest(bytes));
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err("La verificación SHA-1 del archivo falló.".into())
    }
}

fn xml_values(document: &str, tag: &str) -> Vec<String> {
    let opening = format!("<{tag}>");
    let closing = format!("</{tag}>");
    document
        .split(&opening)
        .skip(1)
        .filter_map(|part| {
            part.split_once(&closing)
                .map(|(value, _)| value.trim().to_owned())
        })
        .filter(|value| !value.is_empty())
        .collect()
}

fn neoforge_prefix(minecraft_version: &str) -> String {
    minecraft_version
        .split('.')
        .skip(1)
        .collect::<Vec<_>>()
        .join(".")
}

fn matches_neoforge_version(version: &str, prefix: &str) -> bool {
    version == prefix || version.starts_with(&format!("{prefix}."))
}

fn compare_dotted_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let parsed_left = left
        .split('.')
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>();
    let parsed_right = right
        .split('.')
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>();
    match (parsed_left, parsed_right) {
        (Ok(mut left), Ok(mut right)) => {
            let length = left.len().max(right.len());
            left.resize(length, 0);
            right.resize(length, 0);
            left.cmp(&right)
        }
        _ => left.cmp(right),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        curseforge_file_matches, installed_mod_from_filename, matches_neoforge_version,
        modrinth_resource_pack_version_matches, modrinth_version_matches, neoforge_prefix,
        resolve_curseforge_api_key, validate_filename, validate_java_news_content_path,
        validate_pack_path, validate_project_id, validate_resource_pack_filename,
        validate_search_query, verify_sha1, xml_values, CurseForgeFile, ModrinthFile,
        ModrinthVersion,
    };

    #[test]
    fn validates_official_java_news_content_paths() {
        assert_eq!(
            validate_java_news_content_path("javaPatchNotes/26-4-1.json").unwrap(),
            "javaPatchNotes/26-4-1.json"
        );
        assert!(validate_java_news_content_path("../private.json").is_err());
        assert!(validate_java_news_content_path("javaPatchNotes/../../private.json").is_err());
        assert!(validate_java_news_content_path("https://example.invalid/news.json").is_err());
    }

    #[test]
    fn selected_modrinth_version_must_match_game_loader_and_selected_id() {
        let version = ModrinthVersion {
            id: "selected-id".into(),
            version_number: "1.2.3".into(),
            date_published: "2026-01-01T00:00:00Z".into(),
            files: vec![ModrinthFile {
                url: "https://example.invalid/mod.jar".into(),
                filename: "mod.jar".into(),
                primary: true,
                size: None,
                hashes: None,
            }],
            dependencies: None,
            loaders: vec!["fabric".into()],
        };
        assert!(modrinth_version_matches(
            &version,
            Some("fabric"),
            Some("selected-id")
        ));
        assert!(!modrinth_version_matches(
            &version,
            Some("forge"),
            Some("selected-id")
        ));
        assert!(!modrinth_version_matches(
            &version,
            Some("fabric"),
            Some("another-id")
        ));
    }

    #[test]
    fn resource_pack_versions_require_primary_zip_and_selected_version() {
        let version = ModrinthVersion {
            id: "selected-resource-pack".into(),
            version_number: "1.2.3".into(),
            date_published: "2026-01-01T00:00:00Z".into(),
            files: vec![ModrinthFile {
                url: "https://example.invalid/pack.zip".into(),
                filename: "pack.zip".into(),
                primary: true,
                size: Some(256),
                hashes: None,
            }],
            dependencies: None,
            loaders: Vec::new(),
        };
        assert!(modrinth_resource_pack_version_matches(
            &version,
            Some("selected-resource-pack")
        ));
        assert!(!modrinth_resource_pack_version_matches(
            &version,
            Some("another-version")
        ));
        assert!(validate_resource_pack_filename("resource-pack.zip").is_ok());
        assert!(validate_resource_pack_filename("../outside.zip").is_err());
        assert!(validate_resource_pack_filename("not-a-pack.jar").is_err());
    }

    #[test]
    fn selected_curseforge_file_must_match_id_and_be_installable() {
        let mut file = CurseForgeFile {
            id: 42,
            file_name: "mod-1.2.3.jar".into(),
            display_name: Some("1.2.3".into()),
            file_date: None,
            download_url: Some("https://example.invalid/mod.jar".into()),
            file_length: 128,
            dependencies: None,
            hashes: None,
        };
        assert!(curseforge_file_matches(&file, Some(42)));
        assert!(!curseforge_file_matches(&file, Some(41)));
        file.file_name = "mod-pack.zip".into();
        assert!(!curseforge_file_matches(&file, None));
    }

    #[test]
    fn resolves_curseforge_key_from_environment_before_legacy_storage() {
        let key = "environment-api-key-value";
        assert_eq!(
            resolve_curseforge_api_key(Some(key), Some("legacy-api-key-value".into())).unwrap(),
            Some(key.into())
        );
        assert_eq!(
            resolve_curseforge_api_key(None, Some("legacy-api-key-value".into())).unwrap(),
            Some("legacy-api-key-value".into())
        );
        assert!(resolve_curseforge_api_key(Some("invalid"), None).is_err());
    }

    #[test]
    fn identifies_enabled_and_disabled_mod_files() {
        let enabled = installed_mod_from_filename("cool-mod.jar").unwrap();
        assert_eq!(enabled.filename, "cool-mod.jar");
        assert!(enabled.enabled);

        let disabled = installed_mod_from_filename("cool-mod.jar.disabled").unwrap();
        assert_eq!(disabled.filename, "cool-mod.jar");
        assert!(!disabled.enabled);
        assert!(installed_mod_from_filename("cool-mod.zip").is_none());
    }

    #[test]
    fn validates_catalog_file_names_without_accepting_paths() {
        assert!(validate_filename("cool-mod.jar").is_ok());
        assert!(validate_filename("../cool-mod.jar").is_err());
        assert!(validate_filename("not-a-mod.zip").is_err());
    }

    #[test]
    fn validates_project_ids_before_request_construction() {
        assert!(validate_project_id("XaDC71").is_ok());
        assert!(validate_project_id("../secret").is_err());
    }

    #[test]
    fn allows_empty_catalog_queries_but_rejects_partial_or_oversized_terms() {
        assert_eq!(validate_search_query("").unwrap(), "");
        assert_eq!(validate_search_query("  ").unwrap(), "");
        assert_eq!(validate_search_query("mod").unwrap(), "mod");
        assert!(validate_search_query("a").is_err());
        assert!(validate_search_query(&"x".repeat(121)).is_err());
    }

    #[test]
    fn reads_maven_versions_and_maps_neoforge_major() {
        assert_eq!(
            xml_values("<versions><version>21.0.1</version></versions>", "version"),
            vec!["21.0.1"]
        );
        assert_eq!(neoforge_prefix("1.21.1"), "21.1");
        assert!(matches_neoforge_version("21.1.234", "21.1"));
        assert!(!matches_neoforge_version("21.10.1", "21.1"));
    }

    #[test]
    fn rejects_pack_paths_that_are_unsafe_across_platforms() {
        assert!(validate_pack_path("mods/example.jar").is_ok());
        assert!(validate_pack_path("../outside").is_err());
        assert!(validate_pack_path(r"mods\..\outside").is_err());
        assert!(validate_pack_path("C:/outside").is_err());
    }

    #[test]
    fn maps_supported_loaders_to_curseforge_filter_ids() {
        use super::curseforge_loader_id;
        assert_eq!(curseforge_loader_id("fabric"), Some("4"));
        assert_eq!(curseforge_loader_id("invalid"), None);
    }

    #[test]
    fn verifies_mod_download_hashes_before_installing() {
        assert!(verify_sha1(b"abc", "a9993e364706816aba3e25717850c26c9cd0d89d").is_ok());
        assert!(verify_sha1(b"abc", "0000000000000000000000000000000000000000").is_err());
        assert!(verify_sha1(b"abc", "not-a-hash").is_err());
    }
}
