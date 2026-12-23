use crate::system::secure_store;
use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine as _,
};
use rand::{distr::Alphanumeric, Rng};
use reqwest::{redirect::Policy, Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    net::SocketAddr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};

const MICROSOFT_AUTH: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
const MICROSOFT_TOKEN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBOX_USER_AUTH: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XBOX_XSTS_AUTH: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MINECRAFT_LOGIN: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MINECRAFT_PROFILE: &str = "https://api.minecraftservices.com/minecraft/profile";
const MINECRAFT_SKINS: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
const MINECRAFT_ACTIVE_CAPE: &str =
    "https://api.minecraftservices.com/minecraft/profile/capes/active";
const OAUTH_SCOPE: &str = "XboxLive.signin offline_access";
const MAX_SKIN_BYTES: usize = 1024 * 1024;
const TEXTURES_HOST: &str = "textures.minecraft.net";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicAccount {
    pub username: String,
    pub uuid: String,
    pub skin_url: Option<String>,
    #[serde(default)]
    pub skin_variant: Option<String>,
    #[serde(default)]
    pub cape_urls: Vec<String>,
    #[serde(default)]
    pub capes: Vec<PublicCape>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicCape {
    pub id: String,
    pub url: String,
    pub state: String,
    #[serde(default)]
    pub alias: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct StoredSession {
    account: PublicAccount,
    microsoft_refresh_token: String,
    microsoft_expires_at: u64,
    minecraft_access_token: String,
    minecraft_expires_at: u64,
    #[serde(default)]
    xuid: Option<String>,
}

impl StoredSession {
    pub(crate) fn account_uuid(&self) -> &str {
        &self.account.uuid
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedAccounts {
    pub accounts: Vec<PublicAccount>,
    pub active_uuid: Option<String>,
    pub session_active: bool,
    pub session_error: Option<String>,
}

pub(crate) struct LaunchCredentials {
    pub account: PublicAccount,
    pub access_token: String,
    pub xuid: Option<String>,
}

#[derive(Deserialize)]
struct MicrosoftTokens {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

#[derive(Deserialize)]
struct XboxAuthResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: DisplayClaims,
}

#[derive(Deserialize)]
struct DisplayClaims {
    xui: Vec<XboxUser>,
}

#[derive(Deserialize)]
struct XboxUser {
    uhs: String,
    xid: Option<String>,
}

#[derive(Deserialize)]
struct MinecraftTokenResponse {
    access_token: String,
    expires_in: u64,
}

#[derive(Deserialize)]
struct MinecraftProfile {
    id: String,
    name: String,
    skins: Option<Vec<MinecraftSkin>>,
    #[serde(default)]
    capes: Vec<MinecraftCape>,
}

#[derive(Deserialize)]
struct MinecraftSkin {
    url: String,
    state: String,
    variant: Option<String>,
}

#[derive(Deserialize)]
struct MinecraftCape {
    #[serde(default)]
    id: String,
    url: String,
    state: String,
    #[serde(default)]
    alias: Option<String>,
}

pub async fn login(client_id: &str) -> Result<PublicAccount, String> {
    if client_id.trim().is_empty() {
        return Err("Falta configurar VITE_MICROSOFT_CLIENT_ID. Consulta el README.".into());
    }
    let client = http_client()?;
    let (listener, redirect_uri) = create_callback_listener().await?;
    let state = random_token(32);
    let verifier = random_token(64);
    let challenge = pkce_challenge(&verifier);

    let mut authorize = Url::parse(MICROSOFT_AUTH).map_err(internal_error)?;
    authorize
        .query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_mode", "query")
        .append_pair("scope", OAUTH_SCOPE)
        .append_pair("state", &state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");

    open::that_detached(authorize.as_str())
        .map_err(|error| format!("No se pudo abrir el navegador: {error}"))?;

    let code = wait_for_authorization_code(listener, &state).await?;
    let tokens = exchange_code(&client, client_id, &redirect_uri, &code, &verifier).await?;
    let session = create_session(&client, tokens, None).await?;
    secure_store::save(&session)?;
    Ok(session.account)
}

pub async fn saved_account(client_id: &str) -> Result<Option<PublicAccount>, String> {
    let Some(session) = valid_session(client_id).await? else {
        return Ok(None);
    };
    Ok(Some(session.account))
}

pub async fn saved_accounts(client_id: &str) -> Result<SavedAccounts, String> {
    let active_result = valid_session(client_id).await;
    let active_uuid = secure_store::active_uuid()?;
    let accounts = secure_store::load_all()?
        .into_iter()
        .map(|mut session| {
            normalize_account_textures(&mut session.account);
            session.account
        })
        .collect();

    match active_result {
        Ok(Some(session)) => Ok(SavedAccounts {
            accounts,
            active_uuid: Some(session.account.uuid),
            session_active: true,
            session_error: None,
        }),
        Ok(None) => Ok(SavedAccounts {
            accounts,
            active_uuid: None,
            session_active: false,
            session_error: None,
        }),
        Err(error) => Ok(SavedAccounts {
            accounts,
            active_uuid,
            session_active: false,
            session_error: Some(error),
        }),
    }
}

pub async fn switch_account(client_id: &str, uuid: &str) -> Result<PublicAccount, String> {
    let mut session = secure_store::load_account(uuid)?
        .ok_or_else(|| "La cuenta seleccionada ya no está guardada en este equipo.".to_owned())?;
    normalize_account_textures(&mut session.account);
    let (mut session, _) = refresh_session_if_needed(client_id, session).await?;
    normalize_account_textures(&mut session.account);
    secure_store::save(&session)?;
    Ok(session.account)
}

pub async fn upload_skin(
    client_id: &str,
    skin_base64: &str,
    variant: &str,
) -> Result<PublicAccount, String> {
    if client_id.trim().is_empty() {
        return Err("Falta configurar VITE_MICROSOFT_CLIENT_ID. Consulta el README.".into());
    }
    if !matches!(variant, "classic" | "slim") {
        return Err("El modelo de skin seleccionado no es válido.".into());
    }
    if skin_base64.len() > MAX_SKIN_BYTES.div_ceil(3) * 4 {
        return Err("La skin supera el tamaño máximo de 1 MB.".into());
    }
    let image = STANDARD
        .decode(skin_base64)
        .map_err(|_| "El archivo de skin no es una imagen PNG válida.".to_owned())?;
    validate_skin_png(&image)?;

    let session = valid_session(client_id).await?.ok_or_else(|| {
        "Inicia sesión con una cuenta Microsoft antes de cambiar la skin.".to_owned()
    })?;
    let client = http_client()?;
    upload_skin_image(&client, session, image, variant).await
}

pub async fn set_skin_variant(client_id: &str, variant: &str) -> Result<PublicAccount, String> {
    if client_id.trim().is_empty() {
        return Err("Falta configurar VITE_MICROSOFT_CLIENT_ID. Consulta el README.".into());
    }
    if !matches!(variant, "classic" | "slim") {
        return Err("El modelo de skin seleccionado no es válido.".into());
    }
    let session = valid_session(client_id).await?.ok_or_else(|| {
        "Inicia sesión con una cuenta Microsoft antes de cambiar el modelo de skin.".to_owned()
    })?;
    let skin_url =
        session.account.skin_url.as_deref().ok_or_else(|| {
            "La cuenta no tiene una skin activa para cambiar de modelo.".to_owned()
        })?;
    let image = download_active_skin(skin_url).await?;
    let client = http_client()?;
    upload_skin_image(&client, session, image, variant).await
}

async fn upload_skin_image(
    client: &Client,
    mut session: StoredSession,
    image: Vec<u8>,
    variant: &str,
) -> Result<PublicAccount, String> {
    let file = reqwest::multipart::Part::bytes(image)
        .file_name("skin.png")
        .mime_str("image/png")
        .map_err(internal_error)?;
    let response = client
        .post(MINECRAFT_SKINS)
        .bearer_auth(&session.minecraft_access_token)
        .multipart(
            reqwest::multipart::Form::new()
                .text("variant", variant.to_owned())
                .part("file", file),
        )
        .send()
        .await
        .map_err(network_error)?;
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.map_err(network_error)?;
        return Err(service_error_message(
            "Minecraft Services",
            "cambiar la skin",
            status,
            &body,
        ));
    }

    session.account =
        profile_account(fetch_profile(&client, &session.minecraft_access_token).await?);
    secure_store::save(&session)?;
    Ok(session.account)
}

async fn download_active_skin(source_url: &str) -> Result<Vec<u8>, String> {
    let mut url =
        Url::parse(source_url).map_err(|_| "La URL de la skin activa no es válida.".to_owned())?;
    if url.host_str() != Some(TEXTURES_HOST)
        || url.port().is_some()
        || url.username() != ""
        || url.password().is_some()
        || !url.path().starts_with("/texture/")
        || url.fragment().is_some()
    {
        return Err("La skin activa no apunta a una textura segura de Minecraft.".into());
    }
    if url.scheme() == "http" {
        url.set_scheme("https")
            .map_err(|_| "No se pudo asegurar la conexión con la textura.".to_owned())?;
    } else if url.scheme() != "https" {
        return Err("La skin activa debe usar HTTPS.".into());
    }

    let client = Client::builder()
        .user_agent(concat!("AetherLauncher/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(20))
        .redirect(Policy::none())
        .build()
        .map_err(|error| format!("No se pudo preparar la descarga de la skin: {error}"))?;
    let mut response = client.get(url).send().await.map_err(network_error)?;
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
    let mut image = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network_error)? {
        if image.len().saturating_add(chunk.len()) > MAX_SKIN_BYTES {
            return Err("La skin supera el tamaño máximo de 1 MB.".into());
        }
        image.extend_from_slice(&chunk);
    }
    validate_skin_png(&image)?;
    Ok(image)
}

pub async fn refresh_profile(client_id: &str) -> Result<PublicAccount, String> {
    if client_id.trim().is_empty() {
        return Err("Falta configurar VITE_MICROSOFT_CLIENT_ID. Consulta el README.".into());
    }
    let mut session = valid_session(client_id).await?.ok_or_else(|| {
        "Inicia sesión con una cuenta Microsoft para sincronizar el perfil.".to_owned()
    })?;
    let client = http_client()?;
    session.account =
        profile_account(fetch_profile(&client, &session.minecraft_access_token).await?);
    secure_store::save(&session)?;
    Ok(session.account)
}

pub async fn set_active_cape(
    client_id: &str,
    cape_id: Option<&str>,
) -> Result<PublicAccount, String> {
    if client_id.trim().is_empty() {
        return Err("Falta configurar VITE_MICROSOFT_CLIENT_ID. Consulta el README.".into());
    }
    let mut session = valid_session(client_id)
        .await?
        .ok_or_else(|| "Inicia sesión con una cuenta Microsoft para cambiar la capa.".to_owned())?;
    let client = http_client()?;
    let current_profile = fetch_profile(&client, &session.minecraft_access_token).await?;
    if let Some(cape_id) = cape_id {
        if !current_profile.capes.iter().any(|cape| cape.id == cape_id) {
            return Err("Esa capa no pertenece a la cuenta seleccionada. Sincroniza el perfil e inténtalo de nuevo.".into());
        }
    }

    let request = match cape_id {
        Some(cape_id) => client
            .put(MINECRAFT_ACTIVE_CAPE)
            .bearer_auth(&session.minecraft_access_token)
            .json(&json!({ "capeId": cape_id })),
        None => client
            .delete(MINECRAFT_ACTIVE_CAPE)
            .bearer_auth(&session.minecraft_access_token),
    };
    let response = request.send().await.map_err(network_error)?;
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.map_err(network_error)?;
        return Err(service_error_message(
            "Minecraft Services",
            "cambiar la capa",
            status,
            &body,
        ));
    }

    session.account =
        profile_account(fetch_profile(&client, &session.minecraft_access_token).await?);
    secure_store::save(&session)?;
    Ok(session.account)
}

pub(crate) async fn launch_credentials(client_id: &str) -> Result<LaunchCredentials, String> {
    let session = valid_session(client_id)
        .await?
        .ok_or_else(|| "Inicia sesión con una cuenta Microsoft antes de jugar.".to_owned())?;
    Ok(LaunchCredentials {
        account: session.account,
        access_token: session.minecraft_access_token,
        xuid: session.xuid,
    })
}

async fn valid_session(client_id: &str) -> Result<Option<StoredSession>, String> {
    let Some(mut session) = secure_store::load()? else {
        return Ok(None);
    };
    let mut normalized = normalize_account_textures(&mut session.account);
    let (mut session, refreshed) = refresh_session_if_needed(client_id, session).await?;
    normalized |= normalize_account_textures(&mut session.account);
    if refreshed || normalized {
        secure_store::save(&session)?;
    }
    Ok(Some(session))
}

async fn refresh_session_if_needed(
    client_id: &str,
    mut session: StoredSession,
) -> Result<(StoredSession, bool), String> {
    let now = unix_time()?;
    if session.microsoft_expires_at <= now + 60 || session.minecraft_expires_at <= now + 60 {
        if client_id.trim().is_empty() {
            return Err("Falta configurar VITE_MICROSOFT_CLIENT_ID para renovar la sesión.".into());
        }
        let expected_uuid = session.account_uuid().to_owned();
        let client = http_client()?;
        let tokens = refresh_microsoft_token(&client, client_id, &session).await?;
        session = create_session(&client, tokens, Some(&session)).await?;
        if session.account_uuid() != expected_uuid {
            return Err("Microsoft devolvió un perfil distinto al renovar la sesión.".into());
        }
        return Ok((session, true));
    }
    Ok((session, false))
}

pub fn logout() -> Result<(), String> {
    secure_store::delete()
}

async fn exchange_code(
    client: &Client,
    client_id: &str,
    redirect_uri: &str,
    code: &str,
    verifier: &str,
) -> Result<MicrosoftTokens, String> {
    let response = client
        .post(MICROSOFT_TOKEN)
        .form(&[
            ("client_id", client_id),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("code_verifier", verifier),
            ("scope", OAUTH_SCOPE),
        ])
        .send()
        .await
        .map_err(network_error)?;
    parse_response(response, "Microsoft OAuth").await
}

async fn refresh_microsoft_token(
    client: &Client,
    client_id: &str,
    session: &StoredSession,
) -> Result<MicrosoftTokens, String> {
    let response = client
        .post(MICROSOFT_TOKEN)
        .form(&[
            ("client_id", client_id),
            ("grant_type", "refresh_token"),
            ("refresh_token", &session.microsoft_refresh_token),
            ("scope", OAUTH_SCOPE),
        ])
        .send()
        .await
        .map_err(network_error)?;
    parse_response(response, "renovación de Microsoft").await
}

async fn create_session(
    client: &Client,
    microsoft: MicrosoftTokens,
    previous: Option<&StoredSession>,
) -> Result<StoredSession, String> {
    let response = client
        .post(XBOX_USER_AUTH)
        .json(&json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={}", microsoft.access_token)
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(network_error)?;
    let user_auth: XboxAuthResponse = async_response(response, "Xbox Live").await?;
    let user_hash = user_auth
        .display_claims
        .xui
        .first()
        .map(|user| user.uhs.as_str())
        .ok_or_else(|| "Xbox Live no devolvió el identificador de usuario.".to_owned())?;
    let xuid = user_auth
        .display_claims
        .xui
        .first()
        .and_then(|user| user.xid.clone());

    let response = client
        .post(XBOX_XSTS_AUTH)
        .json(&json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [user_auth.token] },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(network_error)?;
    let xsts: XboxAuthResponse = async_response(response, "Xbox Security Token Service").await?;

    let response = client
        .post(MINECRAFT_LOGIN)
        .json(&json!({
            "identityToken": format!("XBL3.0 x={user_hash};{}", xsts.token)
        }))
        .send()
        .await
        .map_err(network_error)?;
    let minecraft: MinecraftTokenResponse = async_response(response, "Minecraft Services").await?;

    let profile = fetch_profile(client, &minecraft.access_token).await?;
    let now = unix_time()?;
    let refresh_token = microsoft
        .refresh_token
        .or_else(|| previous.map(|session| session.microsoft_refresh_token.clone()))
        .ok_or_else(|| "Microsoft no devolvió un token de renovación.".to_owned())?;

    Ok(StoredSession {
        account: profile_account(profile),
        microsoft_refresh_token: refresh_token,
        microsoft_expires_at: now.saturating_add(microsoft.expires_in),
        minecraft_access_token: minecraft.access_token,
        minecraft_expires_at: now.saturating_add(minecraft.expires_in),
        xuid,
    })
}

async fn fetch_profile(client: &Client, access_token: &str) -> Result<MinecraftProfile, String> {
    let response = client
        .get(MINECRAFT_PROFILE)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(network_error)?;
    async_response(response, "perfil de Minecraft")
        .await
        .map_err(|error| {
            if error.contains("404") {
                "La cuenta Microsoft no tiene un perfil de Minecraft Java Edition.".to_owned()
            } else {
                error
            }
        })
}

fn profile_account(profile: MinecraftProfile) -> PublicAccount {
    let active_skin = profile
        .skins
        .unwrap_or_default()
        .into_iter()
        .find(|skin| skin.state.eq_ignore_ascii_case("ACTIVE"));
    let skin_url = active_skin
        .as_ref()
        .and_then(|skin| normalize_texture_url(&skin.url));
    let skin_variant = active_skin
        .and_then(|skin| skin.variant)
        .map(|variant| variant.to_ascii_lowercase())
        .filter(|variant| matches!(variant.as_str(), "classic" | "slim"));
    let capes: Vec<PublicCape> = profile
        .capes
        .into_iter()
        .filter_map(|cape| {
            Some(PublicCape {
                id: cape.id,
                url: normalize_texture_url(&cape.url)?,
                state: cape.state,
                alias: cape.alias,
            })
        })
        .collect();
    let cape_urls = capes
        .iter()
        .filter(|cape| cape.state.eq_ignore_ascii_case("ACTIVE"))
        .map(|cape| cape.url.clone())
        .collect();
    let mut account = PublicAccount {
        username: profile.name,
        uuid: profile.id,
        skin_url,
        skin_variant,
        cape_urls,
        capes,
    };
    normalize_account_textures(&mut account);
    account
}

fn normalize_account_textures(account: &mut PublicAccount) -> bool {
    let mut changed = false;
    if let Some(url) = account.skin_url.take() {
        let normalized = normalize_texture_url(&url);
        changed |= normalized.as_deref() != Some(url.as_str());
        account.skin_url = normalized;
    }

    account
        .capes
        .retain_mut(|cape| match normalize_texture_url(&cape.url) {
            Some(url) => {
                if url != cape.url {
                    cape.url = url;
                    changed = true;
                }
                true
            }
            None => {
                changed = true;
                false
            }
        });

    let cape_urls: Vec<String> = account
        .capes
        .iter()
        .filter(|cape| cape.state.eq_ignore_ascii_case("ACTIVE"))
        .map(|cape| cape.url.clone())
        .collect();
    if account.cape_urls != cape_urls {
        account.cape_urls = cape_urls;
        changed = true;
    }
    changed
}

fn normalize_texture_url(source_url: &str) -> Option<String> {
    let mut url = Url::parse(source_url).ok()?;
    if url.host_str() != Some(TEXTURES_HOST)
        || url.port().is_some()
        || url.username() != ""
        || url.password().is_some()
        || !url.path().starts_with("/texture/")
        || url.fragment().is_some()
    {
        return None;
    }

    match url.scheme() {
        "http" => url.set_scheme("https").ok()?,
        "https" => {}
        _ => return None,
    }
    Some(url.to_string())
}

fn validate_skin_png(image: &[u8]) -> Result<(), String> {
    if image.len() > MAX_SKIN_BYTES
        || image.len() < 24
        || image.get(..8) != Some(b"\x89PNG\r\n\x1a\n")
        || image.get(12..16) != Some(b"IHDR")
    {
        return Err("La skin debe ser un PNG válido de hasta 1 MB.".into());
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
    Ok(())
}

async fn parse_response<T: for<'de> Deserialize<'de>>(
    response: reqwest::Response,
    service: &str,
) -> Result<T, String> {
    async_response(response, service).await
}

async fn async_response<T: for<'de> Deserialize<'de>>(
    response: reqwest::Response,
    service: &str,
) -> Result<T, String> {
    let status = response.status();
    if !status.is_success() {
        let message = response.text().await.unwrap_or_default();
        return Err(service_error_message(
            service,
            "completar la solicitud",
            status,
            &message,
        ));
    }
    response
        .json::<T>()
        .await
        .map_err(|error| format!("Respuesta no válida de {service}: {error}"))
}

fn safe_message(body: &str) -> String {
    let parsed = serde_json::from_str::<serde_json::Value>(body).ok();
    parsed
        .and_then(|json| {
            json.get("error_description")
                .or_else(|| json.get("errorMessage"))
                .or_else(|| json.get("error"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "Comprueba la conexión y la configuración de la aplicación.".to_owned())
}

fn service_error_message(
    service: &str,
    operation: &str,
    status: reqwest::StatusCode,
    body: &str,
) -> String {
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return format!(
            "{service} limitó temporalmente las solicitudes para {operation} (HTTP 429). Espera un poco antes de volver a intentarlo y evita repetir la acción."
        );
    }

    format!(
        "{service} rechazó la solicitud ({}) para {operation}: {}",
        status.as_u16(),
        safe_message(body)
    )
}

async fn create_callback_listener() -> Result<(TcpListener, String), String> {
    let listener = TcpListener::bind("localhost:0")
        .await
        .map_err(|error| format!("No se pudo iniciar el retorno OAuth local: {error}"))?;
    let address = listener
        .local_addr()
        .map_err(|error| format!("No se pudo obtener el puerto local: {error}"))?;
    Ok((listener, format!("http://localhost:{}", address.port())))
}

async fn wait_for_authorization_code(
    listener: TcpListener,
    expected_state: &str,
) -> Result<String, String> {
    let accept = timeout(Duration::from_secs(300), listener.accept())
        .await
        .map_err(|_| "Se agotó el tiempo de espera del inicio de sesión.".to_owned())?
        .map_err(|error| format!("Falló el retorno local de autenticación: {error}"))?;
    handle_callback(accept.0, accept.1, expected_state).await
}

async fn handle_callback(
    mut stream: TcpStream,
    peer: SocketAddr,
    expected_state: &str,
) -> Result<String, String> {
    if !peer.ip().is_loopback() {
        return Err("Se rechazó un retorno OAuth que no procede del equipo local.".into());
    }
    let mut buffer = [0_u8; 8192];
    let mut count = 0;
    loop {
        let bytes_read = timeout(Duration::from_secs(5), stream.read(&mut buffer[count..]))
            .await
            .map_err(|_| "Tiempo de espera agotado al leer el retorno OAuth.".to_owned())?
            .map_err(|error| format!("No se pudo leer el retorno OAuth: {error}"))?;
        if bytes_read == 0 {
            return Err("El navegador cerró la conexión antes de completar OAuth.".into());
        }
        count += bytes_read;
        if buffer[..count]
            .windows(4)
            .any(|window| window == b"\r\n\r\n")
        {
            break;
        }
        if count == buffer.len() {
            return Err("El retorno OAuth superó el tamaño permitido.".into());
        }
    }
    let request = String::from_utf8_lossy(&buffer[..count]);
    let path = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or_else(|| "El navegador devolvió una solicitud no válida.".to_owned())?;
    let callback = Url::parse(&format!("http://localhost{path}"))
        .map_err(|error| format!("No se pudo interpretar el retorno OAuth: {error}"))?;
    let params: std::collections::HashMap<String, String> =
        callback.query_pairs().into_owned().collect();

    let result = if params.get("state").map(String::as_str) != Some(expected_state) {
        Err("El estado OAuth no coincide; se rechazó el retorno.".to_owned())
    } else if let Some(error) = params.get("error") {
        Err(format!("Microsoft canceló el inicio de sesión: {error}"))
    } else {
        params
            .get("code")
            .cloned()
            .ok_or_else(|| "Microsoft no devolvió un código de autorización.".to_owned())
    };
    let (status, page) = if result.is_ok() {
        (
            "200 OK",
            "Autenticación completada. Ya puedes volver a Aether.",
        )
    } else {
        (
            "400 Bad Request",
            "No se pudo completar la autenticación. Vuelve al launcher.",
        )
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    result
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(concat!("AetherLauncher/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| format!("No se pudo inicializar el cliente de red: {error}"))
}

fn random_token(length: usize) -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(length)
        .map(char::from)
        .collect()
}

fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn unix_time() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|error| format!("El reloj del sistema no es válido: {error}"))
}

fn network_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "Tiempo de espera agotado al conectar con el servicio de autenticación.".to_owned()
    } else {
        format!("Error de red durante la autenticación: {error}")
    }
}

fn internal_error(error: impl std::fmt::Display) -> String {
    format!("Error interno al preparar OAuth: {error}")
}

#[cfg(test)]
mod tests {
    use super::{
        pkce_challenge, profile_account, service_error_message, validate_skin_png, MinecraftProfile,
    };

    fn png_header(width: u32, height: u32) -> Vec<u8> {
        let mut image = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        image.extend_from_slice(&width.to_be_bytes());
        image.extend_from_slice(&height.to_be_bytes());
        image
    }

    #[test]
    fn profile_account_includes_active_skin_model_and_capes() {
        let profile: MinecraftProfile = serde_json::from_value(serde_json::json!({
            "id": "player-id",
            "name": "Player",
            "skins": [
                {"url": "http://textures.minecraft.net/texture/skin", "state": "ACTIVE", "variant": "SLIM"},
                {"url": "https://textures.minecraft.net/texture/old", "state": "INACTIVE", "variant": "CLASSIC"}
            ],
            "capes": [
                {"id": "cape-active", "url": "http://textures.minecraft.net/texture/cape", "state": "ACTIVE", "alias": "Migrator"},
                {"id": "cape-old", "url": "https://textures.minecraft.net/texture/old-cape", "state": "INACTIVE", "alias": "Vanilla"}
            ]
        }))
        .unwrap();
        let account = profile_account(profile);

        assert_eq!(
            account.skin_url.as_deref(),
            Some("https://textures.minecraft.net/texture/skin")
        );
        assert_eq!(account.skin_variant.as_deref(), Some("slim"));
        assert_eq!(
            account.cape_urls,
            vec!["https://textures.minecraft.net/texture/cape"]
        );
        assert_eq!(account.capes.len(), 2);
        assert_eq!(account.capes[0].id, "cape-active");
        assert_eq!(account.capes[0].alias.as_deref(), Some("Migrator"));
        assert_eq!(account.capes[1].state, "INACTIVE");
    }

    #[test]
    fn profile_without_capes_remains_compatible() {
        let profile: MinecraftProfile = serde_json::from_value(serde_json::json!({
            "id": "player-id",
            "name": "Player",
            "skins": []
        }))
        .unwrap();
        let account = profile_account(profile);

        assert!(account.skin_url.is_none());
        assert!(account.cape_urls.is_empty());
        assert!(account.capes.is_empty());
    }

    #[test]
    fn pkce_challenge_matches_rfc_7636_example() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn accepts_modern_and_legacy_skin_dimensions_for_upload() {
        assert!(validate_skin_png(&png_header(64, 64)).is_ok());
        assert!(validate_skin_png(&png_header(64, 32)).is_ok());
        assert!(validate_skin_png(&png_header(128, 128)).is_err());
    }

    #[test]
    fn rate_limit_errors_explain_that_the_service_is_temporarily_throttling_requests() {
        let message = service_error_message(
            "Minecraft Services",
            "cambiar la skin",
            reqwest::StatusCode::TOO_MANY_REQUESTS,
            "",
        );

        assert!(message.contains("HTTP 429"));
        assert!(message.contains("Espera un poco"));
        assert!(!message.contains("Comprueba la conexión"));
    }

    #[test]
    fn normalizes_saved_http_texture_urls_and_discards_untrusted_hosts() {
        let mut account: super::PublicAccount = serde_json::from_value(serde_json::json!({
            "username": "Player",
            "uuid": "player-id",
            "skinUrl": "http://textures.minecraft.net/texture/skin",
            "skinVariant": "classic",
            "capeUrls": ["http://textures.minecraft.net/texture/cape"],
            "capes": [
                {"id": "cape", "url": "http://textures.minecraft.net/texture/cape", "state": "ACTIVE"},
                {"id": "foreign", "url": "https://example.com/texture/not-minecraft", "state": "ACTIVE"}
            ]
        }))
        .unwrap();

        assert!(super::normalize_account_textures(&mut account));
        assert_eq!(
            account.skin_url.as_deref(),
            Some("https://textures.minecraft.net/texture/skin")
        );
        assert_eq!(
            account.cape_urls,
            vec!["https://textures.minecraft.net/texture/cape"]
        );
        assert_eq!(account.capes.len(), 1);
        assert_eq!(
            account.capes[0].url,
            "https://textures.minecraft.net/texture/cape"
        );
    }
}
