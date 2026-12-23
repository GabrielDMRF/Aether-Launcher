use super::{
    downloads::{download_bytes, download_many, safe_relative_path, DownloadItem},
    manifest::{
        fetch_json, rules_allow, AssetIndex, VersionManifest, VersionMetadata, VERSION_MANIFEST_URL,
    },
};
use serde::Serialize;
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
};
use tauri::Manager;
use tokio::fs;

pub(super) static INSTALL_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub version: String,
    pub installed: bool,
}

struct NativeArchive {
    path: PathBuf,
    excludes: Vec<String>,
}

pub async fn install_vanilla(
    app: &tauri::AppHandle,
    version_id: &str,
) -> Result<InstallResult, String> {
    let _install_guard = INSTALL_LOCK.lock().await;
    validate_version_id(version_id)?;
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("No se pudo encontrar la carpeta de datos: {error}"))?;
    let game_dir = app_data.join("game").join("vanilla");
    let version_dir = game_dir.join("versions").join(version_id);
    fs::create_dir_all(&version_dir)
        .await
        .map_err(|error| format!("No se pudo crear la instalación: {error}"))?;
    let installed_marker = version_dir.join(".installed");
    match fs::remove_file(&installed_marker).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("No se pudo preparar la reparación: {error}")),
    }

    let client = reqwest::Client::builder()
        .user_agent(concat!("AetherLauncher/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| format!("No se pudo inicializar el cliente HTTP: {error}"))?;
    let manifest: VersionManifest =
        fetch_json(&client, VERSION_MANIFEST_URL, "manifiesto de Mojang").await?;
    let manifest_entry = manifest
        .versions
        .into_iter()
        .find(|version| version.id == version_id)
        .ok_or_else(|| format!("La versión {version_id} no aparece en el manifiesto oficial."))?;
    let metadata_bytes =
        download_bytes(&client, &manifest_entry.url, manifest_entry.sha1.as_deref()).await?;
    let metadata: VersionMetadata = serde_json::from_slice(&metadata_bytes)
        .map_err(|error| format!("Metadatos no válidos para Minecraft {version_id}: {error}"))?;
    if metadata.id != version_id {
        return Err("El manifiesto devolvió metadatos de una versión diferente.".into());
    }

    let version_json = version_dir.join("version.json");
    fs::write(&version_json, &metadata_bytes)
        .await
        .map_err(|error| format!("No se pudieron guardar los metadatos: {error}"))?;

    let client_jar = metadata
        .downloads
        .get("client")
        .ok_or_else(|| format!("Mojang no publicó el cliente de Minecraft {version_id}."))?;
    let client_path = version_dir.join(format!("{version_id}.jar"));
    let mut downloads = vec![artifact_item(
        client_jar,
        client_path,
        format!("Minecraft {version_id}"),
    )?];
    let mut native_archives = Vec::new();

    for library in &metadata.libraries {
        if !rules_allow(&library.rules) {
            continue;
        }
        let library_downloads = library.downloads.as_ref();
        let base_artifact =
            match library_downloads.and_then(|downloads| downloads.artifact.as_ref()) {
                Some(artifact) => Some(artifact.clone()),
                None if library_downloads.is_none() => {
                    Some(super::manifest::maven_artifact(library, None)?)
                }
                None => None,
            };
        if let Some(artifact) = base_artifact.as_ref() {
            let relative = artifact_relative_path(artifact, &library.name)?;
            let path = game_dir.join("libraries").join(relative);
            let artifact_path = artifact.path.as_deref().unwrap_or_default();
            let is_native = is_native_artifact_path(artifact_path);
            let should_use_native = is_native
                && native_artifact_should_use(library, artifact_path, &metadata.libraries);
            if !is_native || should_use_native {
                downloads.push(artifact_item(
                    artifact,
                    path.clone(),
                    format!("Librería {}", library.name),
                )?);
            }
            if should_use_native {
                native_archives.push(NativeArchive {
                    path,
                    excludes: library
                        .extract
                        .as_ref()
                        .map(|rules| rules.exclude.clone())
                        .unwrap_or_default(),
                });
            }
        }
        if let Some(native_template) = library
            .natives
            .as_ref()
            .and_then(|natives| natives.get(super::manifest::current_os_name()))
        {
            let classifier = native_template.replace("${arch}", native_arch_bits());
            let artifact = library_downloads
                .and_then(|downloads| downloads.classifiers.as_ref())
                .and_then(|classifiers| classifiers.get(&classifier))
                .cloned();
            let artifact = match artifact {
                Some(artifact) => artifact,
                None => super::manifest::maven_artifact(library, Some(&classifier))?,
            };
            let path = game_dir
                .join("libraries")
                .join(artifact_relative_path(&artifact, &library.name)?);
            downloads.push(artifact_item(
                &artifact,
                path.clone(),
                format!("Nativos {}", library.name),
            )?);
            native_archives.push(NativeArchive {
                path,
                excludes: library
                    .extract
                    .as_ref()
                    .map(|rules| rules.exclude.clone())
                    .unwrap_or_default(),
            });
        }
    }

    let assets_index_bytes = download_bytes(
        &client,
        &metadata.asset_index.url,
        metadata.asset_index.sha1.as_deref(),
    )
    .await?;
    let assets_index: AssetIndex = serde_json::from_slice(&assets_index_bytes)
        .map_err(|error| format!("El índice de assets no es válido: {error}"))?;
    let safe_index_id = safe_relative_path(&metadata.asset_index.id)?;
    let asset_index_id = safe_index_id.to_string_lossy().into_owned();
    let indexes_dir = game_dir.join("assets").join("indexes");
    fs::create_dir_all(&indexes_dir)
        .await
        .map_err(|error| format!("No se pudo crear la carpeta de índices: {error}"))?;
    fs::write(
        indexes_dir.join(format!("{asset_index_id}.json")),
        &assets_index_bytes,
    )
    .await
    .map_err(|error| format!("No se pudo guardar el índice de assets: {error}"))?;

    let mut legacy_asset_links = Vec::new();
    for (name, object) in &assets_index.objects {
        validate_sha1(&object.hash)?;
        let relative_name = safe_relative_path(name)?;
        let object_path = game_dir
            .join("assets")
            .join("objects")
            .join(&object.hash[..2])
            .join(&object.hash);
        downloads.push(DownloadItem {
            url: format!(
                "https://resources.download.minecraft.net/{}/{}",
                &object.hash[..2],
                object.hash
            ),
            destination: object_path,
            sha1: Some(object.hash.clone()),
            size: Some(object.size),
            label: format!("Asset {name}"),
        });
        if assets_index.virtual_assets || assets_index.map_to_resources {
            let target_root = if assets_index.virtual_assets {
                game_dir
                    .join("assets")
                    .join("virtual")
                    .join(&asset_index_id)
            } else {
                game_dir.join("resources")
            };
            let target = target_root.join(relative_name);
            legacy_asset_links.push((
                game_dir
                    .join("assets")
                    .join("objects")
                    .join(&object.hash[..2])
                    .join(&object.hash),
                target,
            ));
        }
    }

    if let Some(logging) = &metadata.logging {
        if let Some(client_logging) = &logging.client {
            let relative = safe_relative_path(&client_logging.file.id)?;
            downloads.push(DownloadItem {
                url: client_logging.file.url.clone(),
                destination: game_dir.join("assets").join("log_configs").join(relative),
                sha1: client_logging.file.sha1.clone(),
                size: client_logging.file.size,
                label: "Configuración de logs".into(),
            });
        }
    }

    download_many(app, version_id, downloads).await?;
    let natives_dir = native_library_directory(&metadata, &version_dir)?;
    match fs::remove_dir_all(&natives_dir).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("No se pudo limpiar la caché de nativos: {error}")),
    }
    fs::create_dir_all(&natives_dir)
        .await
        .map_err(|error| format!("No se pudo crear la carpeta de nativos: {error}"))?;
    for archive in native_archives {
        let destination = natives_dir.clone();
        let excludes = archive.excludes;
        let archive_path = archive.path;
        tokio::task::spawn_blocking(move || {
            extract_native_archive(&archive_path, &destination, &excludes)
        })
        .await
        .map_err(|error| format!("Falló la extracción de nativos: {error}"))??;
    }

    for (source, target) in legacy_asset_links {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|error| format!("No se pudo preparar un asset: {error}"))?;
        }
        if target.exists() {
            continue;
        }
        if fs::hard_link(&source, &target).await.is_err() {
            fs::copy(&source, &target)
                .await
                .map_err(|error| format!("No se pudo materializar un asset: {error}"))?;
        }
    }
    fs::write(&installed_marker, b"Aether vanilla installation verified")
        .await
        .map_err(|error| format!("No se pudo registrar la instalación completa: {error}"))?;

    Ok(InstallResult {
        version: version_id.into(),
        installed: true,
    })
}

pub(super) async fn install_version_libraries(
    app: &tauri::AppHandle,
    version_id: &str,
    game_dir: &Path,
    version_dir: &Path,
    metadata: &VersionMetadata,
) -> Result<(), String> {
    let mut downloads = Vec::new();
    let mut native_archives = Vec::new();
    for library in &metadata.libraries {
        if !rules_allow(&library.rules) {
            continue;
        }
        let library_downloads = library.downloads.as_ref();
        let base_artifact =
            match library_downloads.and_then(|downloads| downloads.artifact.as_ref()) {
                Some(artifact) => Some(artifact.clone()),
                None if library_downloads.is_none() => {
                    Some(super::manifest::maven_artifact(library, None)?)
                }
                None => None,
            };
        if let Some(artifact) = base_artifact.as_ref() {
            let artifact_path = artifact.path.as_deref().unwrap_or_default();
            let is_native = is_native_artifact_path(artifact_path);
            let use_native = is_native
                && native_artifact_should_use(library, artifact_path, &metadata.libraries);
            if !is_native || use_native {
                downloads.push(artifact_item(
                    artifact,
                    game_dir
                        .join("libraries")
                        .join(artifact_relative_path(artifact, &library.name)?),
                    format!("Librería {}", library.name),
                )?);
            }
            if use_native {
                native_archives.push(NativeArchive {
                    path: game_dir
                        .join("libraries")
                        .join(artifact_relative_path(artifact, &library.name)?),
                    excludes: library
                        .extract
                        .as_ref()
                        .map(|rules| rules.exclude.clone())
                        .unwrap_or_default(),
                });
            }
        }
        if let Some(native_template) = library
            .natives
            .as_ref()
            .and_then(|natives| natives.get(super::manifest::current_os_name()))
        {
            let classifier = native_template.replace("${arch}", native_arch_bits());
            let artifact = library_downloads
                .and_then(|downloads| downloads.classifiers.as_ref())
                .and_then(|classifiers| classifiers.get(&classifier))
                .cloned();
            let artifact = match artifact {
                Some(artifact) => artifact,
                None => super::manifest::maven_artifact(library, Some(&classifier))?,
            };
            let path = game_dir
                .join("libraries")
                .join(artifact_relative_path(&artifact, &library.name)?);
            downloads.push(artifact_item(
                &artifact,
                path.clone(),
                format!("Nativos {}", library.name),
            )?);
            native_archives.push(NativeArchive {
                path,
                excludes: library
                    .extract
                    .as_ref()
                    .map(|rules| rules.exclude.clone())
                    .unwrap_or_default(),
            });
        }
    }
    download_many(app, version_id, downloads).await?;
    let natives_dir = native_library_directory(metadata, version_dir)?;
    match fs::remove_dir_all(&natives_dir).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("No se pudo limpiar la carpeta de nativos: {error}")),
    }
    fs::create_dir_all(&natives_dir)
        .await
        .map_err(|error| format!("No se pudo crear la carpeta de nativos: {error}"))?;
    for archive in native_archives {
        let destination = natives_dir.clone();
        let excludes = archive.excludes;
        let archive_path = archive.path;
        tokio::task::spawn_blocking(move || {
            extract_native_archive(&archive_path, &destination, &excludes)
        })
        .await
        .map_err(|error| format!("Falló la extracción de nativos: {error}"))??;
    }
    Ok(())
}

pub(super) fn is_native_artifact_path(path: &str) -> bool {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .map_or(false, |name| name.contains("-natives-"))
}

pub(super) fn native_library_directory(
    metadata: &super::manifest::VersionMetadata,
    version_dir: &Path,
) -> Result<PathBuf, String> {
    let natives_dir = version_dir.join("natives");
    let Some(arguments) = metadata.arguments.as_ref() else {
        return Ok(natives_dir);
    };
    let mut jvm_arguments = super::launch::collect_arguments(&arguments.default_user_jvm);
    jvm_arguments.extend(super::launch::collect_arguments(&arguments.jvm));
    let library_path = jvm_arguments
        .iter()
        .filter_map(|argument| {
            argument
                .strip_prefix("-Djava.library.path=${natives_directory}")
                .map(str::to_owned)
        })
        .last();
    let Some(suffix) = library_path else {
        return Ok(natives_dir);
    };
    let suffix = suffix.trim_start_matches(&['/', '\\'][..]);
    if suffix.is_empty() {
        return Ok(natives_dir);
    }
    Ok(natives_dir.join(super::downloads::safe_relative_path(suffix)?))
}

pub(super) fn native_artifact_should_use(
    library: &super::manifest::Library,
    path: &str,
    libraries: &[super::manifest::Library],
) -> bool {
    let architecture = std::env::consts::ARCH;
    if path.contains("arm64") {
        architecture == "aarch64"
    } else {
        architecture != "aarch64" || !has_preferred_arch_native(library, libraries)
    }
}

fn has_preferred_arch_native(
    library: &super::manifest::Library,
    libraries: &[super::manifest::Library],
) -> bool {
    let arch = std::env::consts::ARCH;
    if arch != "aarch64" {
        return false;
    }
    let Some(base) = library.name.rsplit_once(':').map(|(base, _)| base) else {
        return false;
    };
    libraries.iter().any(|candidate| {
        candidate
            .name
            .strip_prefix(base)
            .map_or(false, |suffix| suffix.starts_with(':'))
            && candidate.name.ends_with("arm64")
            && candidate
                .downloads
                .as_ref()
                .and_then(|downloads| downloads.artifact.as_ref())
                .and_then(|artifact| artifact.path.as_deref())
                .map_or(false, is_native_artifact_path)
    })
}

fn artifact_item(
    artifact: &super::manifest::Artifact,
    destination: PathBuf,
    label: String,
) -> Result<DownloadItem, String> {
    Ok(DownloadItem {
        url: artifact.url.clone(),
        destination,
        sha1: artifact.sha1.clone(),
        size: artifact.size,
        label,
    })
}

fn artifact_relative_path(
    artifact: &super::manifest::Artifact,
    coordinate: &str,
) -> Result<PathBuf, String> {
    let path = artifact
        .path
        .as_deref()
        .ok_or_else(|| format!("Mojang no especificó una ruta para la librería {coordinate}."))?;
    safe_relative_path(path)
}

fn validate_version_id(version_id: &str) -> Result<(), String> {
    if version_id.is_empty()
        || !version_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err("El identificador de versión contiene caracteres no permitidos.".into());
    }
    Ok(())
}

fn validate_sha1(hash: &str) -> Result<(), String> {
    if hash.len() != 40 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("El índice de assets contiene un SHA-1 no válido.".into());
    }
    Ok(())
}

pub(super) fn native_arch_bits() -> &'static str {
    if std::env::consts::ARCH.contains("64") {
        "64"
    } else {
        "32"
    }
}

fn extract_native_archive(
    archive_path: &Path,
    output_dir: &Path,
    excludes: &[String],
) -> Result<(), String> {
    let file = std::fs::File::open(archive_path)
        .map_err(|error| format!("No se pudo abrir {}: {error}", archive_path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| format!("El paquete nativo está dañado: {error}"))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("No se pudo leer un archivo nativo: {error}"))?;
        if entry.is_dir() {
            continue;
        }
        let relative = entry
            .enclosed_name()
            .ok_or_else(|| "El paquete nativo contiene una ruta no segura.".to_owned())?
            .to_owned();
        let relative_text = relative.to_string_lossy().replace('\\', "/");
        if excludes
            .iter()
            .any(|excluded| relative_text.starts_with(excluded))
        {
            continue;
        }
        if relative_text.starts_with("META-INF/") || relative_text == "META-INF" {
            continue;
        }
        let filename = relative
            .file_name()
            .ok_or_else(|| "El paquete nativo contiene un archivo sin nombre.".to_owned())?;
        let output = output_dir.join(filename);
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("No se pudo extraer un directorio nativo: {error}"))?;
        }
        let mut file = std::fs::File::create(&output)
            .map_err(|error| format!("No se pudo escribir un nativo: {error}"))?;
        io::copy(&mut entry, &mut file)
            .map_err(|error| format!("No se pudo extraer un nativo: {error}"))?;
        file.flush()
            .map_err(|error| format!("No se pudo finalizar la extracción: {error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        extract_native_archive, native_library_directory, validate_sha1, validate_version_id,
    };
    use std::{
        fs,
        io::Write,
        path::{Path, PathBuf},
        time::{SystemTime, UNIX_EPOCH},
    };

    fn temporary_directory() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("aether-native-test-{}-{nonce}", std::process::id()))
    }

    #[test]
    fn validates_version_ids_before_using_them_as_paths() {
        assert!(validate_version_id("1.21.5").is_ok());
        assert!(validate_version_id("../outside").is_err());
        assert!(validate_version_id("release/1").is_err());
    }

    #[test]
    fn validates_asset_hash_length_and_alphabet() {
        assert!(validate_sha1("a9993e364706816aba3e25717850c26c9cd0d89d").is_ok());
        assert!(validate_sha1("not-a-hash").is_err());
    }

    #[test]
    fn uses_mojangs_configured_java_library_path_for_natives() {
        let metadata: super::super::manifest::VersionMetadata =
            serde_json::from_value(serde_json::json!({
                "id": "26.4.1",
                "mainClass": "net.minecraft.client.main.Main",
                "assetIndex": {"id": "26.4", "url": "https://example.invalid/index.json"},
                "downloads": {},
                "libraries": [],
                "arguments": {
                    "game": [],
                    "jvm": [
                        "-Djava.library.path=${natives_directory}/java"
                    ]
                }
            }))
            .unwrap();

        assert_eq!(
            native_library_directory(&metadata, Path::new("versions/fabric-test")).unwrap(),
            Path::new("versions/fabric-test/natives/java")
        );
    }

    #[test]
    fn flattens_native_library_files_into_the_java_search_directory() {
        let root = temporary_directory();
        let archive_path = root.join("lwjgl-natives.jar");
        let output_dir = root.join("natives/java");
        fs::create_dir_all(&output_dir).unwrap();
        let archive_file = fs::File::create(&archive_path).unwrap();
        let mut archive = zip::ZipWriter::new(archive_file);
        archive
            .start_file(
                "windows/x64/org/lwjgl/lwjgl.dll",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        archive.write_all(b"native library").unwrap();
        archive.finish().unwrap();

        extract_native_archive(&archive_path, &output_dir, &[]).unwrap();

        assert_eq!(
            fs::read(output_dir.join("lwjgl.dll")).unwrap(),
            b"native library"
        );
        assert!(!output_dir.join("windows").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
