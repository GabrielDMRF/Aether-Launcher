use super::{
    downloads::sha1_file,
    manifest::{rules_allow, LaunchArgument, VersionMetadata},
};
use crate::auth::LaunchCredentials;
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    time::Instant,
};
use tauri::{Emitter, Manager};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchResult {
    pub version: String,
    pub process_id: u32,
}

pub async fn version_is_installed(
    app: &tauri::AppHandle,
    version_id: &str,
) -> Result<bool, String> {
    let version_dir = version_directory(app, version_id)?;
    let metadata_path = version_dir.join("version.json");
    match tokio::fs::metadata(version_dir.join(".installed")).await {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => {
            return Err(format!(
                "No se pudo comprobar el estado de instalación: {error}"
            ))
        }
    }
    let jar_path = version_dir.join(format!("{version_id}.jar"));
    let metadata = match tokio::fs::read(&metadata_path).await {
        Ok(bytes) => serde_json::from_slice::<VersionMetadata>(&bytes).map_err(|error| {
            format!("Los metadatos locales de Minecraft están dañados: {error}")
        })?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => {
            return Err(format!(
                "No se pudieron leer los metadatos instalados: {error}"
            ))
        }
    };
    if metadata.id != version_id {
        return Err("La instalación local corresponde a otra versión.".into());
    }
    let natives_dir = super::installer::native_library_directory(&metadata, &version_dir)?;
    let mut native_entries = match tokio::fs::read_dir(&natives_dir).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => {
            return Err(format!(
                "No se pudo comprobar las bibliotecas nativas instaladas: {error}"
            ))
        }
    };
    if native_entries
        .next_entry()
        .await
        .map_err(|error| format!("No se pudieron comprobar las bibliotecas nativas: {error}"))?
        .is_none()
    {
        return Ok(false);
    }
    let game_dir = version_dir
        .ancestors()
        .nth(2)
        .ok_or_else(|| "No se pudo resolver la carpeta de juego.".to_owned())?
        .to_owned();
    let Some(client) = metadata.downloads.get("client") else {
        return Ok(false);
    };
    let jar_metadata = match tokio::fs::metadata(&jar_path).await {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => {
            return Err(format!(
                "No se pudo revisar el cliente de Minecraft: {error}"
            ))
        }
    };
    if client.size.map_or(false, |size| size != jar_metadata.len()) {
        return Ok(false);
    }
    if let Some(expected_hash) = client.sha1.as_deref() {
        let actual_hash = sha1_file(&jar_path).await?;
        if !actual_hash.eq_ignore_ascii_case(expected_hash) {
            return Ok(false);
        }
    }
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
            if super::installer::is_native_artifact_path(artifact_path) {
                if super::installer::native_artifact_should_use(
                    library,
                    artifact_path,
                    &metadata.libraries,
                ) {
                    let relative = super::downloads::safe_relative_path(artifact_path)?;
                    if !game_dir.join("libraries").join(relative).is_file() {
                        return Ok(false);
                    }
                }
            } else {
                let Some(relative) = artifact.path.as_deref() else {
                    return Ok(false);
                };
                let relative = super::downloads::safe_relative_path(relative)?;
                if !game_dir.join("libraries").join(relative).is_file() {
                    return Ok(false);
                }
            }
        }
        if let Some(native_template) = library
            .natives
            .as_ref()
            .and_then(|natives| natives.get(super::manifest::current_os_name()))
        {
            let classifier =
                native_template.replace("${arch}", super::installer::native_arch_bits());
            let native_artifact = library_downloads
                .and_then(|downloads| downloads.classifiers.as_ref())
                .and_then(|classifiers| classifiers.get(&classifier))
                .cloned();
            let native_artifact = match native_artifact {
                Some(artifact) => artifact,
                None => super::manifest::maven_artifact(library, Some(&classifier))?,
            };
            let Some(native_path) = native_artifact.path.as_deref() else {
                return Ok(false);
            };
            let native_path = super::downloads::safe_relative_path(native_path)?;
            if !game_dir.join("libraries").join(native_path).is_file() {
                return Ok(false);
            }
        }
    }
    let asset_index_id = super::downloads::safe_relative_path(&metadata.asset_index.id)?;
    if !game_dir
        .join("assets")
        .join("indexes")
        .join(format!("{}.json", asset_index_id.display()))
        .is_file()
    {
        return Ok(false);
    }
    Ok(true)
}

pub async fn launch_vanilla(
    app: &tauri::AppHandle,
    version_id: &str,
    client_id: &str,
    credentials: LaunchCredentials,
) -> Result<LaunchResult, String> {
    let game_dir = game_directory(app)?;
    launch_with_configuration(
        app,
        version_id,
        client_id,
        credentials,
        game_dir,
        2048,
        Vec::new(),
        None,
        None,
    )
    .await
}

pub async fn launch_instance(
    app: &tauri::AppHandle,
    instance: &crate::instances::GameInstance,
    client_id: &str,
    credentials: LaunchCredentials,
) -> Result<LaunchResult, String> {
    let launch_version_id = instance
        .loader_profile_id
        .as_deref()
        .unwrap_or(&instance.version_id);
    launch_with_configuration(
        app,
        launch_version_id,
        client_id,
        credentials,
        PathBuf::from(&instance.game_directory),
        instance.ram_mb,
        instance.jvm_args.clone(),
        instance.java_path.clone(),
        Some(instance.id.clone()),
    )
    .await
}

async fn launch_with_configuration(
    app: &tauri::AppHandle,
    version_id: &str,
    client_id: &str,
    credentials: LaunchCredentials,
    instance_game_directory: PathBuf,
    ram_mb: u32,
    custom_jvm_args: Vec<String>,
    java_path: Option<String>,
    instance_id: Option<String>,
) -> Result<LaunchResult, String> {
    if !version_is_installed(app, version_id).await? {
        return Err(format!(
            "Minecraft {version_id} no está instalado o su cliente no pasó la verificación. Instálalo de nuevo."
        ));
    }
    let version_dir = version_directory(app, version_id)?;
    let game_dir = version_dir
        .ancestors()
        .nth(2)
        .ok_or_else(|| "No se pudo resolver la carpeta de juego.".to_owned())?
        .to_owned();
    tokio::fs::create_dir_all(&instance_game_directory)
        .await
        .map_err(|error| format!("No se pudo preparar la carpeta de la instancia: {error}"))?;
    let metadata_path = version_dir.join("version.json");
    let metadata_bytes = tokio::fs::read(&metadata_path)
        .await
        .map_err(|error| format!("No se pudo leer la configuración del juego: {error}"))?;
    let metadata: VersionMetadata = serde_json::from_slice(&metadata_bytes)
        .map_err(|error| format!("Los metadatos de lanzamiento no son válidos: {error}"))?;

    let java_major = metadata
        .java_version
        .as_ref()
        .map(|java| java.major_version)
        .unwrap_or_else(|| inferred_java_major(version_id));
    let java = find_java(java_major, java_path.as_deref()).await?;
    let classpath = build_classpath(&metadata, &game_dir, version_id)?;
    let natives_dir = version_dir.join("natives");
    let assets_root = game_dir.join("assets");
    let mut variables = HashMap::new();
    let account_uuid = credentials.account.uuid;
    let access_token = credentials.access_token;
    let auth_session = format!("token:{access_token}:{account_uuid}");
    variables.insert("auth_player_name", credentials.account.username);
    variables.insert("auth_uuid", account_uuid);
    variables.insert("auth_access_token", access_token);
    variables.insert("auth_xuid", credentials.xuid.unwrap_or_default());
    variables.insert("auth_session", auth_session);
    variables.insert("user_type", "msa".to_owned());
    variables.insert("user_properties", "{}".to_owned());
    variables.insert("version_name", version_id.to_owned());
    variables.insert(
        "version_type",
        metadata.version_type.unwrap_or_else(|| "release".into()),
    );
    variables.insert(
        "game_directory",
        instance_game_directory.to_string_lossy().into_owned(),
    );
    variables.insert("assets_root", assets_root.to_string_lossy().into_owned());
    variables.insert("assets_index_name", metadata.asset_index.id.clone());
    variables.insert(
        "natives_directory",
        natives_dir.to_string_lossy().into_owned(),
    );
    variables.insert(
        "library_directory",
        game_dir.join("libraries").to_string_lossy().into_owned(),
    );
    variables.insert("classpath", classpath.clone());
    variables.insert(
        "classpath_separator",
        if cfg!(windows) {
            ";".into()
        } else {
            ":".into()
        },
    );
    variables.insert("launcher_name", "Aether".into());
    variables.insert("launcher_version", env!("CARGO_PKG_VERSION").into());
    variables.insert("clientid", client_id.to_owned());
    variables.insert("resolution_width", "1280".into());
    variables.insert("resolution_height", "720".into());
    variables.insert("quickPlaySingleplayer", String::new());
    variables.insert("quickPlayMultiplayer", String::new());
    variables.insert("quickPlayRealms", String::new());
    variables.insert("quickPlayPath", String::new());
    variables.insert("path", String::new());
    if let Some(logging) = &metadata.logging {
        if let Some(client_logging) = &logging.client {
            let log_file = super::downloads::safe_relative_path(&client_logging.file.id)?;
            let log_path = game_dir.join("assets").join("log_configs").join(log_file);
            variables.insert("path", log_path.to_string_lossy().into_owned());
        }
    }

    let mut args = Vec::new();
    if let Some(launch_arguments) = &metadata.arguments {
        args.extend(collect_arguments(&launch_arguments.default_user_jvm));
        args.extend(collect_arguments(&launch_arguments.jvm));
    } else {
        args.extend([
            format!("-Djava.library.path={}", natives_dir.display()),
            "-cp".to_owned(),
            classpath.clone(),
        ]);
    }
    args.extend(custom_jvm_args);
    args.retain(|argument| !argument.starts_with("-Xms") && !argument.starts_with("-Xmx"));
    args.push("-Xms512M".into());
    args.push(format!("-Xmx{ram_mb}M"));
    if let Some(logging) = &metadata.logging {
        if let Some(client_logging) = &logging.client {
            args.push(client_logging.argument.clone());
        }
    }
    let mut args = args
        .into_iter()
        .map(|argument| substitute(&argument, &variables))
        .collect::<Vec<_>>();
    if !args.iter().any(|argument| argument == &classpath) {
        args.push("-cp".into());
        args.push(classpath);
    }
    args.push(metadata.main_class);

    let game_arguments = if let Some(launch_arguments) = &metadata.arguments {
        collect_arguments(&launch_arguments.game)
    } else if let Some(legacy) = &metadata.minecraft_arguments {
        shlex::split(legacy)
            .ok_or_else(|| "Los argumentos heredados de Minecraft no son válidos.".to_owned())?
    } else {
        return Err("La versión no declara argumentos de lanzamiento compatibles.".into());
    };
    args.extend(
        game_arguments
            .into_iter()
            .map(|argument| substitute(&argument, &variables)),
    );

    let mut child = Command::new(&java);
    configure_java_command(child.as_std_mut());
    child
        .args(args)
        .current_dir(&instance_game_directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let process = child
        .spawn()
        .map_err(|error| format!("No se pudo iniciar Java ({}): {error}", java.display()))?;
    let process_id = process
        .id()
        .ok_or_else(|| "Java se inició sin un identificador de proceso.".to_owned())?;
    spawn_log_forwarding(app.clone(), process, version_id.to_owned(), instance_id);
    Ok(LaunchResult {
        version: version_id.into(),
        process_id,
    })
}

fn version_directory(app: &tauri::AppHandle, version_id: &str) -> Result<PathBuf, String> {
    if version_id.is_empty()
        || !version_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err("El identificador de versión no es válido.".into());
    }
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("No se pudo encontrar la carpeta de datos: {error}"))?;
    Ok(app_data
        .join("game")
        .join("vanilla")
        .join("versions")
        .join(version_id))
}

fn game_directory(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("No se pudo encontrar la carpeta de datos: {error}"))?;
    Ok(app_data.join("game").join("vanilla"))
}

fn build_classpath(
    metadata: &VersionMetadata,
    game_dir: &Path,
    version_id: &str,
) -> Result<String, String> {
    let mut entries = Vec::new();
    for library in &metadata.libraries {
        if !rules_allow(&library.rules) {
            continue;
        }
        let library_downloads = library.downloads.as_ref();
        let artifact = match library_downloads.and_then(|downloads| downloads.artifact.as_ref()) {
            Some(artifact) => Some(artifact.clone()),
            None if library_downloads.is_none() => {
                Some(super::manifest::maven_artifact(library, None)?)
            }
            None => None,
        };
        let Some(artifact) = artifact.as_ref() else {
            continue;
        };
        if super::installer::is_native_artifact_path(artifact.path.as_deref().unwrap_or_default()) {
            continue;
        }
        let relative = artifact
            .path
            .as_deref()
            .ok_or_else(|| format!("Falta la ruta de la librería {}.", library.name))?;
        let relative = super::downloads::safe_relative_path(relative)?;
        let path = game_dir.join("libraries").join(relative);
        if !path.is_file() {
            return Err(format!(
                "Falta la librería {}. Vuelve a instalar Minecraft {version_id}.",
                library.name
            ));
        }
        entries.push(path);
    }
    entries.push(
        version_directory_from_game_dir(game_dir, version_id).join(format!("{version_id}.jar")),
    );
    Ok(entries
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(if cfg!(windows) { ";" } else { ":" }))
}

fn version_directory_from_game_dir(game_dir: &Path, version_id: &str) -> PathBuf {
    game_dir.join("versions").join(version_id)
}

pub(super) fn collect_arguments(arguments: &[LaunchArgument]) -> Vec<String> {
    let mut values = Vec::new();
    for argument in arguments {
        match argument {
            LaunchArgument::Plain(value) => values.push(value.clone()),
            LaunchArgument::Conditional(conditional)
                if conditional.rules.is_empty()
                    || rules_allow(&Some(conditional.rules.clone())) =>
            {
                match &conditional.value {
                    super::manifest::ArgumentValue::One(value) => values.push(value.clone()),
                    super::manifest::ArgumentValue::Many(items) => values.extend(items.clone()),
                }
            }
            LaunchArgument::Conditional(_) => {}
        }
    }
    values
}

fn substitute(value: &str, variables: &HashMap<&str, String>) -> String {
    variables
        .iter()
        .fold(value.to_owned(), |expanded, (key, replacement)| {
            expanded.replace(&format!("${{{key}}}"), replacement)
        })
}

fn inferred_java_major(version_id: &str) -> u32 {
    let mut parts = version_id.split('.');
    let _major = parts.next();
    let minor = parts
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    let patch = parts
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    match (minor, patch) {
        (minor, patch) if minor > 20 || (minor == 20 && patch >= 5) => 21,
        (18..=20, _) => 17,
        (17, _) => 16,
        _ => 8,
    }
}

pub(super) async fn find_java(
    required_major: u32,
    configured_path: Option<&str>,
) -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Some(configured_path) = configured_path {
        let candidate = PathBuf::from(configured_path);
        if !candidate.is_absolute() || !candidate.is_file() {
            return Err(
                "La ruta de Java de esta instancia no apunta a un archivo disponible.".into(),
            );
        }
        candidates.push(candidate);
    } else {
        if let Some(java_home) = std::env::var_os("JAVA_HOME") {
            candidates.push(
                PathBuf::from(java_home)
                    .join("bin")
                    .join(java_executable_name()),
            );
        }
        candidates.push(PathBuf::from(java_executable_name()));
    }

    let mut found_major = None;
    for candidate in candidates {
        let mut command = Command::new(&candidate);
        configure_java_command(command.as_std_mut());
        let output = command.arg("-version").output().await;
        let output = match output {
            Ok(output) => output,
            Err(error) if configured_path.is_some() => {
                return Err(format!("No se pudo ejecutar el Java configurado: {error}"))
            }
            Err(_) => continue,
        };
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        if let Some(found_version) = parse_java_major(&text) {
            if found_version >= required_major {
                return Ok(candidate);
            }
            found_major.get_or_insert(found_version);
        }
    }
    if let Some(found_major) = found_major {
        return Err(format!(
            "Minecraft necesita Java {required_major} o posterior; la instancia tiene Java {found_major}. Actualiza la ruta de Java y vuelve a intentarlo."
        ));
    }
    if configured_path.is_some() {
        return Err(
            "No se pudo obtener la versión del Java configurado para esta instancia.".into(),
        );
    }
    Err(format!(
        "No se encontró Java {required_major} en JAVA_HOME ni en PATH. La instalación automática de Java se añadirá en una fase posterior."
    ))
}

fn configure_java_command(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        command.creation_flags(0x0800_0000);
    }

    #[cfg(not(windows))]
    let _ = command;
}

fn java_executable_name() -> &'static str {
    if cfg!(windows) {
        "java.exe"
    } else {
        "java"
    }
}

fn parse_java_major(output: &str) -> Option<u32> {
    let marker = output
        .split_once("version \"")
        .map(|(_, rest)| rest)
        .or_else(|| output.split_once("openjdk ").map(|(_, rest)| rest))?;
    let version = marker
        .split(|character: char| !character.is_ascii_digit() && character != '.')
        .find(|part| part.chars().any(|character| character.is_ascii_digit()))?;
    let mut parts = version.split('.');
    let first = parts.next()?.parse::<u32>().ok()?;
    if first == 1 {
        parts.next()?.parse::<u32>().ok()
    } else {
        Some(first)
    }
}

fn spawn_log_forwarding(
    app: tauri::AppHandle,
    mut child: Child,
    version: String,
    instance_id: Option<String>,
) {
    let started_at = Instant::now();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_app = app.clone();
    let stdout_version = version.clone();
    let stderr_app = app.clone();
    let stderr_version = version.clone();
    let stdout_task = tokio::spawn(async move {
        if let Some(stdout) = stdout {
            forward_lines(stdout_app, stdout, stdout_version, "stdout").await;
        }
    });
    let stderr_task = tokio::spawn(async move {
        if let Some(stderr) = stderr {
            forward_lines(stderr_app, stderr, stderr_version, "stderr").await;
        }
    });
    tokio::spawn(async move {
        let status = child.wait().await;
        let _ = stdout_task.await;
        let _ = stderr_task.await;
        let mut payload = match status {
            Ok(status) => serde_json::json!({
                "version": version,
                "code": status.code(),
                "success": status.success(),
            }),
            Err(error) => serde_json::json!({
                "version": version,
                "error": error.to_string(),
            }),
        };
        if let Some(instance_id) = instance_id {
            match crate::instances::record_play_time(
                &app,
                &instance_id,
                started_at.elapsed().as_secs(),
            ) {
                Ok(instance) => {
                    payload["instanceId"] = serde_json::json!(instance.id);
                    payload["playedSeconds"] = serde_json::json!(instance.played_seconds);
                }
                Err(error) => payload["playTimeError"] = serde_json::json!(error),
            }
        }
        let _ = app.emit("minecraft-exit", payload);
    });
}

async fn forward_lines<R>(
    app: tauri::AppHandle,
    reader: R,
    version: String,
    stream_name: &'static str,
) where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut lines = BufReader::new(reader).lines();
    loop {
        match lines.next_line().await {
            Ok(Some(line)) => {
                let _ = app.emit(
                    "minecraft-log",
                    serde_json::json!({
                        "version": version,
                        "stream": stream_name,
                        "line": line,
                    }),
                );
            }
            Ok(None) => break,
            Err(error) => {
                let _ = app.emit(
                    "minecraft-log",
                    serde_json::json!({
                        "version": version,
                        "stream": stream_name,
                        "line": format!("Error leyendo salida del juego: {error}"),
                    }),
                );
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{collect_arguments, inferred_java_major, parse_java_major, substitute};
    use crate::game::manifest::{ArgumentValue, ConditionalArgument, LaunchArgument};
    use std::collections::HashMap;

    #[cfg(windows)]
    #[test]
    fn configured_processes_suppress_console_and_keep_captured_output() {
        let mut command = std::process::Command::new("cmd.exe");
        super::configure_java_command(&mut command);
        let output = command.args(["/C", "echo", "captured"]).output().unwrap();

        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("captured"));
    }

    #[test]
    fn parses_modern_and_legacy_java_versions() {
        assert_eq!(
            parse_java_major("openjdk version \"21.0.4\" 2024"),
            Some(21)
        );
        assert_eq!(parse_java_major("java version \"1.8.0_402\""), Some(8));
        assert_eq!(inferred_java_major("1.21.1"), 21);
        assert_eq!(inferred_java_major("1.20.4"), 17);
    }

    #[test]
    fn expands_launch_placeholders_without_shell_interpretation() {
        let mut variables = HashMap::new();
        variables.insert("game_directory", "C:\\Games\\Aether".to_owned());
        let expanded = substitute("--gameDir ${game_directory}", &variables);
        assert_eq!(expanded, "--gameDir C:\\Games\\Aether");
    }

    #[test]
    fn preserves_plain_game_argument_order() {
        let args = vec![
            LaunchArgument::Plain("--username".into()),
            LaunchArgument::Plain("${auth_player_name}".into()),
        ];
        assert_eq!(
            collect_arguments(&args),
            vec!["--username".to_owned(), "${auth_player_name}".to_owned()]
        );
    }

    #[test]
    fn includes_unconditional_default_jvm_arguments() {
        let args = vec![LaunchArgument::Conditional(ConditionalArgument {
            rules: Vec::new(),
            value: ArgumentValue::One("-XX:+UseCompactObjectHeaders".into()),
        })];
        assert_eq!(
            collect_arguments(&args),
            vec!["-XX:+UseCompactObjectHeaders".to_owned()]
        );
    }
}
