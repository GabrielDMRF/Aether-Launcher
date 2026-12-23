use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::{process::Command, sync::OnceLock};

pub const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameVersion {
    pub id: String,
    pub version_type: String,
    pub release_time: String,
}

#[derive(Deserialize)]
pub(super) struct VersionManifest {
    pub versions: Vec<ManifestVersion>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ManifestVersion {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: String,
    pub url: String,
    pub sha1: Option<String>,
    pub release_time: String,
}

#[derive(Clone, Deserialize)]
pub(super) struct VersionMetadata {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: Option<String>,
    #[serde(rename = "mainClass")]
    pub main_class: String,
    #[serde(rename = "assetIndex")]
    pub asset_index: AssetIndexInfo,
    pub downloads: std::collections::HashMap<String, Artifact>,
    pub libraries: Vec<Library>,
    pub arguments: Option<Arguments>,
    #[serde(rename = "minecraftArguments")]
    pub minecraft_arguments: Option<String>,
    #[serde(rename = "javaVersion")]
    pub java_version: Option<JavaVersion>,
    pub logging: Option<Logging>,
}

#[derive(Clone, Deserialize)]
pub(super) struct JavaVersion {
    #[serde(rename = "majorVersion")]
    pub major_version: u32,
}

#[derive(Clone, Deserialize)]
pub(super) struct Logging {
    pub client: Option<ClientLogging>,
}

#[derive(Clone, Deserialize)]
pub(super) struct ClientLogging {
    pub argument: String,
    pub file: LoggingFile,
}

#[derive(Clone, Deserialize)]
pub(super) struct LoggingFile {
    pub id: String,
    pub url: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Clone, Deserialize)]
pub(super) struct AssetIndexInfo {
    pub id: String,
    pub url: String,
    pub sha1: Option<String>,
}

#[derive(Clone, Deserialize)]
pub(super) struct Artifact {
    pub path: Option<String>,
    pub url: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Clone, Deserialize)]
pub(super) struct Library {
    pub name: String,
    pub url: Option<String>,
    pub downloads: Option<LibraryDownloads>,
    pub natives: Option<std::collections::HashMap<String, String>>,
    pub rules: Option<Vec<Rule>>,
    pub extract: Option<ExtractRules>,
}

#[derive(Clone, Deserialize)]
pub(super) struct LibraryDownloads {
    pub artifact: Option<Artifact>,
    pub classifiers: Option<std::collections::HashMap<String, Artifact>>,
}

#[derive(Clone, Deserialize)]
pub(super) struct ExtractRules {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Clone, Deserialize)]
pub(super) struct AssetIndex {
    pub objects: std::collections::HashMap<String, AssetObject>,
    #[serde(rename = "virtual", default)]
    pub virtual_assets: bool,
    #[serde(default)]
    pub map_to_resources: bool,
}

#[derive(Clone, Deserialize)]
pub(super) struct AssetObject {
    pub hash: String,
    pub size: u64,
}

#[derive(Clone, Deserialize)]
pub(super) struct Arguments {
    pub game: Vec<LaunchArgument>,
    #[serde(default)]
    pub jvm: Vec<LaunchArgument>,
    #[serde(rename = "default-user-jvm", default)]
    pub default_user_jvm: Vec<LaunchArgument>,
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub(super) enum LaunchArgument {
    Plain(String),
    Conditional(ConditionalArgument),
}

#[derive(Clone, Deserialize)]
pub(super) struct ConditionalArgument {
    #[serde(default)]
    pub rules: Vec<Rule>,
    pub value: ArgumentValue,
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub(super) enum ArgumentValue {
    One(String),
    Many(Vec<String>),
}

#[derive(Clone, Deserialize)]
pub(super) struct Rule {
    pub action: String,
    pub os: Option<RuleOs>,
    #[serde(default)]
    pub features: std::collections::HashMap<String, bool>,
}

#[derive(Clone, Deserialize)]
pub(super) struct RuleOs {
    pub name: Option<String>,
    pub arch: Option<String>,
    #[serde(rename = "versionRange")]
    pub version_range: Option<VersionRange>,
}

#[derive(Clone, Deserialize)]
pub(super) struct VersionRange {
    pub min: Option<String>,
    pub max: Option<String>,
}

pub(super) fn maven_artifact(
    library: &Library,
    classifier: Option<&str>,
) -> Result<Artifact, String> {
    let (coordinate, extension) = library
        .name
        .split_once('@')
        .map_or((library.name.as_str(), "jar"), |(name, extension)| {
            (name, extension)
        });
    let parts = coordinate.split(':').collect::<Vec<_>>();
    if !(3..=4).contains(&parts.len())
        || parts.iter().any(|part| {
            part.is_empty()
                || part
                    .chars()
                    .any(|character| matches!(character, '/' | '\\'))
        })
        || extension.is_empty()
        || extension
            .chars()
            .any(|character| matches!(character, '/' | '\\'))
    {
        return Err(format!(
            "Coordenadas Maven no válidas para {}.",
            library.name
        ));
    }

    let group_path = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let classifier = classifier.or_else(|| parts.get(3).copied());
    let suffix = classifier.map_or_else(String::new, |value| format!("-{value}"));
    let file_name = format!("{artifact}-{version}{suffix}.{extension}");
    let path = format!("{group_path}/{artifact}/{version}/{file_name}");
    let base_url = library
        .url
        .as_deref()
        .unwrap_or("https://libraries.minecraft.net/");
    let base_url = base_url.trim_end_matches('/');

    Ok(Artifact {
        path: Some(path.clone()),
        url: format!("{base_url}/{path}"),
        sha1: None,
        size: None,
    })
}

pub(super) async fn fetch_json<T: for<'de> Deserialize<'de>>(
    client: &Client,
    url: &str,
    service: &str,
) -> Result<T, String> {
    let parsed =
        reqwest::Url::parse(url).map_err(|error| format!("URL de {service} no válida: {error}"))?;
    if parsed.scheme() != "https" {
        return Err(format!("Se rechazó una URL no segura para {service}."));
    }
    let response = client
        .get(parsed)
        .send()
        .await
        .map_err(|error| format!("No se pudo descargar {service}: {error}"))?;
    if response.url().scheme() != "https" {
        return Err(format!(
            "Se rechazó una redirección no segura de {service}."
        ));
    }
    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "{service} respondió con estado HTTP {}.",
            status.as_u16()
        ));
    }
    response
        .json::<T>()
        .await
        .map_err(|error| format!("La respuesta de {service} no es válida: {error}"))
}

pub async fn list_versions() -> Result<Vec<GameVersion>, String> {
    let client = Client::builder()
        .user_agent(concat!("AetherLauncher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(20))
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|error| format!("No se pudo inicializar el cliente HTTP: {error}"))?;
    let manifest: VersionManifest =
        fetch_json(&client, VERSION_MANIFEST_URL, "manifiesto de Mojang").await?;
    Ok(manifest
        .versions
        .into_iter()
        .filter(|version| version.version_type == "release")
        .map(|version| GameVersion {
            id: version.id,
            version_type: version.version_type,
            release_time: version.release_time,
        })
        .collect())
}

pub(super) fn current_os_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "osx"
    }
    #[cfg(target_os = "linux")]
    {
        "linux"
    }
}

fn current_os_version() -> Option<&'static str> {
    static VERSION: OnceLock<Option<String>> = OnceLock::new();
    VERSION
        .get_or_init(|| {
            #[cfg(target_os = "windows")]
            let output = Command::new("cmd").args(["/C", "ver"]).output().ok()?;
            #[cfg(target_os = "macos")]
            let output = Command::new("sw_vers")
                .arg("-productVersion")
                .output()
                .ok()?;
            #[cfg(target_os = "linux")]
            let output = Command::new("uname").arg("-r").output().ok()?;
            let text = String::from_utf8_lossy(&output.stdout);
            text.split(|character: char| !character.is_ascii_digit() && character != '.')
                .find(|version| version.contains('.'))
                .map(str::to_owned)
        })
        .as_deref()
}

fn version_matches_range(version: &str, range: &VersionRange) -> bool {
    range.min.as_deref().map_or(true, |minimum| {
        matches!(
            compare_versions(version, minimum),
            Some(std::cmp::Ordering::Equal | std::cmp::Ordering::Greater)
        )
    }) && range.max.as_deref().map_or(true, |maximum| {
        matches!(
            compare_versions(version, maximum),
            Some(std::cmp::Ordering::Equal | std::cmp::Ordering::Less)
        )
    })
}

fn compare_versions(left: &str, right: &str) -> Option<std::cmp::Ordering> {
    let left = left
        .split('.')
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let right = right
        .split('.')
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    for index in 0..left.len().max(right.len()) {
        match left
            .get(index)
            .copied()
            .unwrap_or(0)
            .cmp(&right.get(index).copied().unwrap_or(0))
        {
            std::cmp::Ordering::Equal => {}
            order => return Some(order),
        }
    }
    Some(std::cmp::Ordering::Equal)
}

pub(super) fn rules_allow(rules: &Option<Vec<Rule>>) -> bool {
    let Some(rules) = rules else {
        return true;
    };
    let current_os = current_os_name();
    let current_arch = std::env::consts::ARCH;
    let mut allowed = false;
    for rule in rules {
        let os_matches = rule.os.as_ref().map_or(true, |os| {
            let name_matches = os.name.as_deref().map_or(true, |name| name == current_os);
            let arch_matches = os.arch.as_deref().map_or(true, |arch| match arch {
                "x86" => current_arch == "x86",
                "x86_64" => current_arch == "x86_64",
                _ => arch == current_arch,
            });
            let version_matches = os.version_range.as_ref().map_or(true, |range| {
                current_os_version()
                    .map(|version| version_matches_range(version, range))
                    .unwrap_or(false)
            });
            name_matches && arch_matches && version_matches
        });
        let features_match = rule
            .features
            .iter()
            .all(|(feature, expected)| feature_enabled(feature) == *expected);
        if os_matches && features_match {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

fn feature_enabled(feature: &str) -> bool {
    match feature {
        "is_demo_user"
        | "has_custom_resolution"
        | "is_quick_play_singleplayer"
        | "is_quick_play_multiplayer"
        | "is_quick_play_realms" => false,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{rules_allow, Rule, RuleOs};

    #[test]
    fn parses_official_manifest_release_time_field() {
        let version: super::ManifestVersion = serde_json::from_str(
            r#"{"id":"1.21.5","type":"release","url":"https://example.invalid/version.json","sha1":"0123456789012345678901234567890123456789","releaseTime":"2025-03-25T12:00:00+00:00"}"#,
        )
        .unwrap();
        assert_eq!(version.id, "1.21.5");
        assert_eq!(version.release_time, "2025-03-25T12:00:00+00:00");
    }

    #[test]
    fn libraries_without_rules_are_allowed() {
        assert!(rules_allow(&None));
    }

    #[test]
    fn rules_use_last_matching_action() {
        let rules = Some(vec![
            Rule {
                action: "allow".into(),
                os: None,
                features: Default::default(),
            },
            Rule {
                action: "disallow".into(),
                os: Some(RuleOs {
                    name: Some(super::current_os_name().into()),
                    arch: None,
                    version_range: None,
                }),
                features: Default::default(),
            },
        ]);
        assert!(!rules_allow(&rules));
    }

    #[test]
    fn skips_arguments_for_features_the_launcher_does_not_enable() {
        let rules = Some(vec![Rule {
            action: "allow".into(),
            os: None,
            features: [("is_demo_user".to_owned(), true)].into(),
        }]);
        assert!(!rules_allow(&rules));
    }

    #[test]
    fn compares_dotted_os_version_ranges_numerically() {
        use super::{compare_versions, VersionRange};
        assert_eq!(
            compare_versions("10.0.26200", "10.0.17134"),
            Some(std::cmp::Ordering::Greater)
        );
        assert!(super::version_matches_range(
            "10.0.26200",
            &VersionRange {
                min: Some("10.0.17134".into()),
                max: None,
            }
        ));
    }

    #[test]
    fn parses_current_mojang_default_user_jvm_manifest_shape() {
        let metadata: super::VersionMetadata = serde_json::from_str(
            r#"{
                "id": "test-version",
                "type": "release",
                "mainClass": "net.minecraft.client.main.Main",
                "assetIndex": {"id": "test", "url": "https://example.invalid/index.json"},
                "assets": "test",
                "downloads": {},
                "libraries": [],
                "arguments": {
                    "game": [],
                    "default-user-jvm": [
                        {"value": ["-XX:+UseCompactObjectHeaders"]},
                        {
                            "rules": [{
                                "action": "allow",
                                "os": {
                                    "name": "windows",
                                    "versionRange": {"min": "10.0.17134"}
                                }
                            }],
                            "value": "-XX:+UseZGC"
                        }
                    ]
                }
            }"#,
        )
        .unwrap();
        let arguments = metadata.arguments.unwrap().default_user_jvm;
        assert_eq!(arguments.len(), 2);
        assert!(matches!(
            &arguments[0],
            super::LaunchArgument::Conditional(argument) if argument.rules.is_empty()
        ));
    }

    #[test]
    fn resolves_legacy_maven_library_coordinates() {
        let library: super::Library = serde_json::from_str(
            r#"{"name":"org.example:sample:1.2.3","url":"https://repo.example/maven"}"#,
        )
        .unwrap();
        let artifact = super::maven_artifact(&library, Some("natives-windows-64")).unwrap();
        assert_eq!(
            artifact.path.as_deref(),
            Some("org/example/sample/1.2.3/sample-1.2.3-natives-windows-64.jar")
        );
        assert_eq!(
            artifact.url,
            "https://repo.example/maven/org/example/sample/1.2.3/sample-1.2.3-natives-windows-64.jar"
        );
    }
}
