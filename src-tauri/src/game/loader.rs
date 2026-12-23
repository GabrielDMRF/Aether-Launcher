use super::{
    downloads::{download_bytes, sha1_bytes},
    installer::{install_vanilla, install_version_libraries, InstallResult, INSTALL_LOCK},
    manifest::VersionMetadata,
};
use crate::{content, instances};
use futures_util::StreamExt;
use reqwest::{Client, Url};
use serde_json::{Map, Value};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tauri::Manager;
use tokio::{fs, process::Command};

const MAX_INSTALLER_BYTES: usize = 128 * 1024 * 1024;

pub async fn install_loader(
    app: &tauri::AppHandle,
    instance_id: &str,
    loader: &str,
    loader_version: &str,
) -> Result<InstallResult, String> {
    let instance = instances::get(app, instance_id)?;
    let available = content::list_loader_versions(loader, &instance.version_id).await?;
    if !available
        .iter()
        .any(|entry| entry.version == loader_version)
    {
        return Err("La versión del loader ya no aparece en el catálogo oficial.".into());
    }

    install_vanilla(app, &instance.version_id).await?;
    let _install_guard = INSTALL_LOCK.lock().await;
    let game_root = game_root(app)?;
    let client = http_client()?;
    let (profile_id, profile) = match loader {
        "fabric" | "quilt" => {
            let url = match loader {
                "fabric" => format!(
                    "https://meta.fabricmc.net/v2/versions/loader/{}/{}/profile/json",
                    instance.version_id, loader_version
                ),
                _ => format!(
                    "https://meta.quiltmc.org/v3/versions/loader/{}/{}/profile/json",
                    instance.version_id, loader_version
                ),
            };
            let bytes = download_bytes(&client, &url, None).await?;
            let profile: Value = serde_json::from_slice(&bytes).map_err(|error| {
                format!("El perfil oficial del loader no es JSON válido: {error}")
            })?;
            let id = profile
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| "El perfil oficial del loader no incluye un ID.".to_owned())?
                .to_owned();
            (id, profile)
        }
        "forge" | "neoforge" => {
            let (installer_url, sha1_url) =
                installer_urls(loader, &instance.version_id, loader_version)?;
            let jar_bytes = download_checked_installer(&client, &installer_url, &sha1_url).await?;
            let installer_dir = game_root.join("installers");
            fs::create_dir_all(&installer_dir).await.map_err(|error| {
                format!("No se pudo preparar el instalador del loader: {error}")
            })?;
            let installer_path =
                installer_dir.join(format!("{loader}-{loader_version}-installer.jar"));
            fs::write(&installer_path, jar_bytes)
                .await
                .map_err(|error| format!("No se pudo guardar el instalador oficial: {error}"))?;
            let base_metadata = read_version_metadata(&game_root, &instance.version_id).await?;
            let java_major = base_metadata
                .java_version
                .as_ref()
                .map(|java| java.major_version)
                .unwrap_or(17);
            let java = super::launch::find_java(java_major, None).await?;
            let output = Command::new(java)
                .arg("-jar")
                .arg(&installer_path)
                .arg("--installClient")
                .arg(&game_root)
                .stdin(Stdio::null())
                .output()
                .await
                .map_err(|error| {
                    format!("No se pudo ejecutar el instalador de {loader}: {error}")
                })?;
            let _ = fs::remove_file(&installer_path).await;
            if !output.status.success() {
                let details = String::from_utf8_lossy(&output.stderr);
                let details = details.trim();
                return Err(if details.is_empty() {
                    format!(
                        "El instalador oficial de {loader} terminó con código {:?}.",
                        output.status
                    )
                } else {
                    format!("Falló la instalación oficial de {loader}: {details}")
                });
            }
            locate_generated_profile(&game_root, loader, loader_version, &instance.version_id)
                .await?
        }
        _ => return Err("El loader seleccionado no es compatible.".into()),
    };

    if !valid_version_id(&profile_id) {
        return Err("El perfil oficial contiene un identificador de versión no válido.".into());
    }
    let base_metadata = read_version_json(&game_root, &instance.version_id).await?;
    let merged = merge_profile(base_metadata, profile, &profile_id)?;
    let metadata: VersionMetadata = serde_json::from_value(merged.clone())
        .map_err(|error| format!("El perfil de {loader} no se puede lanzar: {error}"))?;
    let profile_dir = game_root.join("versions").join(&profile_id);
    fs::create_dir_all(&profile_dir)
        .await
        .map_err(|error| format!("No se pudo crear el perfil de {loader}: {error}"))?;
    match fs::remove_file(profile_dir.join(".installed")).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "No se pudo preparar la reparación del loader: {error}"
            ))
        }
    }
    fs::write(
        profile_dir.join("version.json"),
        serde_json::to_vec_pretty(&merged)
            .map_err(|error| format!("No se pudo serializar el perfil del loader: {error}"))?,
    )
    .await
    .map_err(|error| format!("No se pudo guardar el perfil de {loader}: {error}"))?;
    copy_base_client(&game_root, &instance.version_id, &profile_id).await?;
    install_version_libraries(app, &profile_id, &game_root, &profile_dir, &metadata).await?;
    fs::write(
        profile_dir.join(".installed"),
        b"Aether loader profile verified",
    )
    .await
    .map_err(|error| format!("No se pudo registrar la instalación completa del loader: {error}"))?;
    instances::set_loader_profile(app, instance_id, loader, loader_version, &profile_id)?;
    Ok(InstallResult {
        version: profile_id,
        installed: true,
    })
}

fn installer_urls(
    loader: &str,
    minecraft_version: &str,
    version: &str,
) -> Result<(String, String), String> {
    let (base, artifact, artifact_version) = match loader {
        "forge" => {
            let artifact_version = format!("{minecraft_version}-{version}");
            (
                "https://maven.minecraftforge.net/net/minecraftforge/forge",
                "forge",
                artifact_version,
            )
        }
        "neoforge" => (
            "https://maven.neoforged.net/releases/net/neoforged/neoforge",
            "neoforge",
            version.to_owned(),
        ),
        _ => return Err("El instalador seleccionado no es compatible.".into()),
    };
    let filename = format!("{artifact}-{artifact_version}-installer.jar");
    let base_url = format!("{base}/{artifact_version}/{filename}");
    Ok((base_url.clone(), format!("{base_url}.sha1")))
}

async fn download_checked_installer(
    client: &Client,
    installer_url: &str,
    checksum_url: &str,
) -> Result<Vec<u8>, String> {
    let checksum_bytes = download_bytes(client, checksum_url, None).await?;
    let checksum_text = std::str::from_utf8(&checksum_bytes)
        .map_err(|error| format!("El checksum del instalador no es UTF-8 válido: {error}"))?;
    let expected = checksum_text
        .split_whitespace()
        .next()
        .ok_or_else(|| "El servidor oficial no publicó un checksum del instalador.".to_owned())?;
    if expected.len() != 40 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("El servidor oficial publicó un checksum SHA-1 no válido.".into());
    }
    let url = Url::parse(installer_url)
        .map_err(|error| format!("La URL del instalador no es válida: {error}"))?;
    if url.scheme() != "https" {
        return Err("Se rechazó un instalador no seguro.".into());
    }
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("No se pudo descargar el instalador oficial: {error}"))?
        .error_for_status()
        .map_err(|error| format!("El servidor rechazó el instalador: {error}"))?;
    if response.url().scheme() != "https"
        || response
            .content_length()
            .map_or(false, |size| size > MAX_INSTALLER_BYTES as u64)
    {
        return Err(
            "El instalador excede el límite permitido o redirigió a una conexión no segura.".into(),
        );
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| format!("No se pudo leer el instalador: {error}"))?;
        if bytes.len() + chunk.len() > MAX_INSTALLER_BYTES {
            return Err("El instalador oficial supera el límite de 128 MB.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if !sha1_bytes(&bytes).eq_ignore_ascii_case(expected) {
        return Err("El checksum SHA-1 del instalador no coincide con el servidor oficial.".into());
    }
    Ok(bytes)
}

async fn locate_generated_profile(
    game_root: &Path,
    loader: &str,
    loader_version: &str,
    minecraft_version: &str,
) -> Result<(String, Value), String> {
    let versions_dir = game_root.join("versions");
    let mut directories = fs::read_dir(&versions_dir)
        .await
        .map_err(|error| format!("No se pudo leer el directorio de perfiles: {error}"))?;
    let mut matches = Vec::new();
    while let Some(entry) = directories
        .next_entry()
        .await
        .map_err(|error| format!("No se pudo enumerar los perfiles: {error}"))?
    {
        if !entry
            .file_type()
            .await
            .map_err(|error| format!("No se pudo revisar un perfil: {error}"))?
            .is_dir()
        {
            continue;
        }
        let directory = entry.path();
        let candidates = [
            directory.join("version.json"),
            directory.join(format!("{}.json", entry.file_name().to_string_lossy())),
        ];
        for path in candidates {
            let contents = match fs::read(&path).await {
                Ok(contents) => contents,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(format!("No se pudo leer un perfil instalado: {error}")),
            };
            let Ok(profile) = serde_json::from_slice::<Value>(&contents) else {
                continue;
            };
            let id = profile
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let parent = profile
                .get("inheritsFrom")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let id_lower = id.to_ascii_lowercase();
            if parent == minecraft_version
                && id_lower.contains(loader)
                && id_lower.contains(&loader_version.to_ascii_lowercase())
            {
                matches.push((id.to_owned(), profile));
            }
        }
    }
    matches
        .pop()
        .ok_or_else(|| format!("El instalador oficial no creó el perfil esperado de {loader}."))
}

fn merge_profile(mut base: Value, profile: Value, profile_id: &str) -> Result<Value, String> {
    let base_object = base
        .as_object_mut()
        .ok_or_else(|| "Los metadatos base de Minecraft no son un objeto JSON.".to_owned())?;
    let profile_object = profile
        .as_object()
        .ok_or_else(|| "Los metadatos del loader no son un objeto JSON.".to_owned())?;
    for key in [
        "type",
        "mainClass",
        "minimumLauncherVersion",
        "javaVersion",
        "logging",
        "minecraftArguments",
    ] {
        if let Some(value) = profile_object.get(key) {
            base_object.insert(key.to_owned(), value.clone());
        }
    }
    if profile_object.contains_key("minecraftArguments")
        && !profile_object.contains_key("arguments")
    {
        base_object.remove("arguments");
    }
    base_object.insert("id".into(), Value::String(profile_id.to_owned()));
    base_object.remove("inheritsFrom");

    let base_libraries = base_object
        .get("libraries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let profile_libraries = profile_object
        .get("libraries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut libraries = base_libraries;
    let mut positions = libraries
        .iter()
        .enumerate()
        .filter_map(|(index, library)| {
            library
                .get("name")
                .and_then(Value::as_str)
                .map(|name| (name.to_owned(), index))
        })
        .collect::<std::collections::HashMap<_, _>>();
    for library in profile_libraries {
        let name = library
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if let Some(index) = positions.get(name).copied() {
            libraries[index] = library;
        } else {
            positions.insert(name.to_owned(), libraries.len());
            libraries.push(library);
        }
    }
    normalize_loader_libraries(&mut libraries)?;
    base_object.insert("libraries".into(), Value::Array(libraries));
    merge_launch_arguments(base_object, profile_object)?;
    Ok(base)
}

fn normalize_loader_libraries(libraries: &mut [Value]) -> Result<(), String> {
    for library_value in libraries {
        let Some(expected_sha1) = library_value.get("sha1").and_then(Value::as_str) else {
            continue;
        };
        if library_value
            .get("downloads")
            .and_then(Value::as_object)
            .and_then(|downloads| downloads.get("artifact"))
            .is_some()
        {
            continue;
        }
        let library: super::manifest::Library = serde_json::from_value(library_value.clone())
            .map_err(|error| {
                format!("Los metadatos de una librería del loader no son válidos: {error}")
            })?;
        let mut artifact = super::manifest::maven_artifact(&library, None)?;
        artifact.sha1 = Some(expected_sha1.to_owned());
        artifact.size = library_value.get("size").and_then(Value::as_u64);
        library_value["downloads"] = serde_json::json!({
            "artifact": {
                "path": artifact.path,
                "url": artifact.url,
                "sha1": artifact.sha1,
                "size": artifact.size
            }
        });
    }
    Ok(())
}

fn merge_launch_arguments(
    base: &mut Map<String, Value>,
    profile: &Map<String, Value>,
) -> Result<(), String> {
    let Some(child_arguments) = profile.get("arguments").and_then(Value::as_object) else {
        return Ok(());
    };
    let mut arguments = base
        .get("arguments")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for key in ["game", "jvm", "default-user-jvm"] {
        if let Some(child) = child_arguments.get(key).and_then(Value::as_array) {
            let values = arguments
                .entry(key.to_owned())
                .or_insert_with(|| Value::Array(Vec::new()));
            let Some(values) = values.as_array_mut() else {
                return Err(format!("Los argumentos {key} del perfil no son una lista."));
            };
            values.extend(child.iter().cloned());
        }
    }
    base.insert("arguments".into(), Value::Object(arguments));
    Ok(())
}

async fn copy_base_client(game_root: &Path, base_id: &str, profile_id: &str) -> Result<(), String> {
    let base_client = game_root
        .join("versions")
        .join(base_id)
        .join(format!("{base_id}.jar"));
    let profile_dir = game_root.join("versions").join(profile_id);
    fs::create_dir_all(&profile_dir)
        .await
        .map_err(|error| format!("No se pudo preparar el cliente del loader: {error}"))?;
    fs::copy(&base_client, profile_dir.join(format!("{profile_id}.jar")))
        .await
        .map_err(|error| format!("No se pudo enlazar el cliente base al loader: {error}"))?;
    Ok(())
}

async fn read_version_metadata(
    game_root: &Path,
    version_id: &str,
) -> Result<VersionMetadata, String> {
    let bytes = fs::read(
        game_root
            .join("versions")
            .join(version_id)
            .join("version.json"),
    )
    .await
    .map_err(|error| format!("No se pudieron leer los metadatos de Minecraft: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Los metadatos base de Minecraft no son válidos: {error}"))
}

async fn read_version_json(game_root: &Path, version_id: &str) -> Result<Value, String> {
    let bytes = fs::read(
        game_root
            .join("versions")
            .join(version_id)
            .join("version.json"),
    )
    .await
    .map_err(|error| format!("No se pudieron leer los metadatos de Minecraft: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Los metadatos base de Minecraft no son válidos: {error}"))
}

fn game_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("No se pudo encontrar la carpeta de datos: {error}"))?;
    Ok(app_data.join("game").join("vanilla"))
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(concat!("AetherLauncher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|error| format!("No se pudo inicializar el instalador de loaders: {error}"))
}

fn valid_version_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+'))
}

#[cfg(test)]
mod tests {
    use super::{merge_profile, valid_version_id};
    use serde_json::json;

    #[test]
    fn merges_loader_libraries_arguments_and_main_class_with_vanilla_metadata() {
        let base = json!({
            "id": "1.21.1",
            "mainClass": "net.minecraft.Main",
            "assetIndex": {"id": "1.21"},
            "assets": "1.21",
            "downloads": {"client": {"url": "https://example.invalid/client.jar"}},
            "libraries": [{"name": "base:library:1"}],
            "arguments": {"game": ["--username"], "jvm": []}
        });
        let profile = json!({
            "id": "fabric-loader-0.16.0-1.21.1",
            "inheritsFrom": "1.21.1",
            "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
            "libraries": [{"name": "fabric:loader:0.16.0"}],
            "arguments": {"game": ["--fabric"]}
        });
        let merged = merge_profile(base, profile, "fabric-loader-0.16.0-1.21.1").unwrap();
        assert_eq!(
            merged["mainClass"],
            "net.fabricmc.loader.impl.launch.knot.KnotClient"
        );
        assert_eq!(merged["libraries"].as_array().unwrap().len(), 2);
        assert_eq!(merged["arguments"]["game"].as_array().unwrap().len(), 2);
        assert_eq!(
            merged["downloads"]["client"]["url"],
            "https://example.invalid/client.jar"
        );
    }

    #[test]
    fn merges_current_minecraft_and_fabric_profile_shape_without_losing_java_requirement() {
        let base = json!({
            "id": "26.4.1",
            "type": "release",
            "mainClass": "net.minecraft.client.main.Main",
            "assetIndex": {
                "id": "36",
                "url": "https://example.invalid/36.json",
                "sha1": "0000000000000000000000000000000000000000"
            },
            "downloads": {
                "client": {
                    "url": "https://example.invalid/client.jar",
                    "sha1": "0000000000000000000000000000000000000000",
                    "size": 1
                }
            },
            "javaVersion": {
                "component": "java-runtime-epsilon",
                "majorVersion": 25
            },
            "libraries": [],
            "arguments": {
                "default-user-jvm": [{
                    "rules": [{"action": "allow", "os": {"name": "windows"}}],
                    "value": ["-XX:+UseCompactObjectHeaders"]
                }],
                "jvm": ["-cp", "${classpath}"],
                "game": ["--username", "${auth_player_name}"]
            }
        });
        let profile = json!({
            "id": "fabric-loader-0.20.1-26.4.1",
            "inheritsFrom": "26.4.1",
            "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
            "libraries": [],
            "arguments": {
                "game": [],
                "jvm": [
                    "-XX:+UnlockDiagnosticVMOptions",
                    "-DFabricMcEmu= net.minecraft.client.main.Main "
                ]
            }
        });

        let merged = merge_profile(base, profile, "fabric-loader-0.20.1-26.4.1").unwrap();
        let metadata: super::super::manifest::VersionMetadata =
            serde_json::from_value(merged.clone()).unwrap();

        assert_eq!(
            metadata.java_version.unwrap().major_version,
            25,
            "the loader must retain Mojang's required Java major version"
        );
        assert_eq!(
            metadata.main_class,
            "net.fabricmc.loader.impl.launch.knot.KnotClient"
        );
        assert_eq!(
            merged["arguments"]["jvm"][3],
            "-DFabricMcEmu= net.minecraft.client.main.Main "
        );
        assert_eq!(
            merged["arguments"]["default-user-jvm"][0]["value"][0],
            "-XX:+UseCompactObjectHeaders"
        );
    }

    #[test]
    fn rejects_loader_profile_ids_that_could_escape_versions_directory() {
        assert!(valid_version_id("fabric-loader-0.16.0-1.21.1"));
        assert!(!valid_version_id("../outside"));
    }
}
