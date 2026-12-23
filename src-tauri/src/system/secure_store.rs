use crate::auth::StoredSession;
use keyring::Entry;
use rand::{distr::Alphanumeric, Rng};

const KEYRING_SERVICE: &str = "com.aether.launcher";
const KEYRING_USER: &str = "minecraft-account";
const CURSEFORGE_USER: &str = "curseforge-api-key";
const SESSION_MARKER: &str = "aether-session-v1";
const SESSION_CHUNK_UTF16_LIMIT: usize = 1000;
const MAX_SESSION_CHUNKS: usize = 64;

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredAccounts {
    active_uuid: Option<String>,
    accounts: Vec<StoredSession>,
}

fn entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .map_err(|error| format!("No se pudo acceder al almacén seguro del sistema: {error}"))
}

fn chunk_entry(generation: &str, index: usize) -> Result<Entry, String> {
    Entry::new(
        KEYRING_SERVICE,
        &format!("{KEYRING_USER}-{generation}-{index}"),
    )
    .map_err(|error| format!("No se pudo acceder al almacén seguro del sistema: {error}"))
}

fn curseforge_entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, CURSEFORGE_USER)
        .map_err(|error| format!("No se pudo acceder al almacén seguro del sistema: {error}"))
}

pub fn load_curseforge_key() -> Result<Option<String>, String> {
    match curseforge_entry()?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(format!(
            "No se pudo leer la clave del almacén seguro: {error}"
        )),
    }
}

pub fn save(session: &StoredSession) -> Result<(), String> {
    let mut stored = read_accounts()?;
    stored
        .accounts
        .retain(|account| account.account_uuid() != session.account_uuid());
    stored.accounts.insert(0, session.clone());
    stored.active_uuid = Some(session.account_uuid().to_owned());
    write_accounts(&stored)
}

pub fn load() -> Result<Option<StoredSession>, String> {
    let stored = read_accounts()?;
    let Some(active_uuid) = stored.active_uuid else {
        return Ok(None);
    };
    Ok(stored
        .accounts
        .into_iter()
        .find(|session| session.account_uuid() == active_uuid))
}

pub fn load_all() -> Result<Vec<StoredSession>, String> {
    Ok(read_accounts()?.accounts)
}

pub fn load_account(uuid: &str) -> Result<Option<StoredSession>, String> {
    Ok(read_accounts()?
        .accounts
        .into_iter()
        .find(|session| session.account_uuid() == uuid))
}

pub fn active_uuid() -> Result<Option<String>, String> {
    Ok(read_accounts()?.active_uuid)
}

pub fn delete() -> Result<(), String> {
    let mut stored = read_accounts()?;
    let Some(active_uuid) = stored.active_uuid.take() else {
        return Ok(());
    };
    stored
        .accounts
        .retain(|account| account.account_uuid() != active_uuid);
    write_accounts(&stored)
}

fn read_accounts() -> Result<StoredAccounts, String> {
    let stored = match entry()?.get_password() {
        Ok(value) => value,
        Err(keyring::Error::NoEntry) => return Ok(StoredAccounts::default()),
        Err(error) => {
            return Err(format!(
                "No se pudo leer la sesión del almacén seguro: {error}"
            ))
        }
    };
    let serialized = if let Some((generation, count)) = parse_session_marker(&stored)? {
        let mut serialized = String::new();
        for index in 0..count {
            let chunk = chunk_entry(&generation, index)
                .and_then(|credential| credential.get_password().map_err(|error| error.to_string()))
                .map_err(|error| {
                    format!("No se pudo leer la sesión del almacén seguro: {error}")
                })?;
            serialized.push_str(&chunk);
        }
        serialized
    } else {
        stored
    };
    parse_accounts(&serialized)
}

fn parse_accounts(serialized: &str) -> Result<StoredAccounts, String> {
    let value: serde_json::Value = serde_json::from_str(serialized)
        .map_err(|error| format!("La sesión guardada está dañada o no es compatible: {error}"))?;
    if value.get("accounts").is_some() {
        let stored: StoredAccounts = serde_json::from_value(value)
            .map_err(|error| format!("La lista de cuentas guardada no es válida: {error}"))?;
        if stored.active_uuid.as_deref().is_some_and(|active_uuid| {
            !stored
                .accounts
                .iter()
                .any(|account| account.account_uuid() == active_uuid)
        }) {
            return Err("La cuenta activa no coincide con las cuentas guardadas.".into());
        }
        return Ok(stored);
    }

    let session: StoredSession = serde_json::from_value(value)
        .map_err(|error| format!("La sesión guardada está dañada o no es compatible: {error}"))?;
    Ok(StoredAccounts {
        active_uuid: Some(session.account_uuid().to_owned()),
        accounts: vec![session],
    })
}

fn write_accounts(stored: &StoredAccounts) -> Result<(), String> {
    let serialized = serde_json::to_string(stored)
        .map_err(|error| format!("No se pudo serializar la sesión: {error}"))?;
    let chunks = split_session(&serialized);
    if chunks.len() > MAX_SESSION_CHUNKS {
        return Err(
            "Las cuentas guardadas superan el tamaño admitido por el almacén seguro.".into(),
        );
    }

    let root = entry()?;
    let previous = match root.get_password() {
        Ok(value) => Some(value),
        Err(keyring::Error::NoEntry) => None,
        Err(error) => {
            return Err(format!(
                "No se pudo leer la sesión anterior del almacén seguro: {error}"
            ))
        }
    };
    let previous_chunks = previous
        .as_deref()
        .map(parse_session_marker)
        .transpose()?
        .flatten();
    let generation = random_generation();

    for (index, chunk) in chunks.iter().enumerate() {
        let result = chunk_entry(&generation, index).and_then(|credential| {
            credential
                .set_password(chunk)
                .map_err(|error| format!("No se pudo guardar un fragmento de la sesión: {error}"))
        });
        if let Err(error) = result {
            let cleanup_error = cleanup_chunks(&generation, index).err();
            return Err(match cleanup_error {
                Some(cleanup_error) => format!("{error}; además, {cleanup_error}"),
                None => error,
            });
        }
    }

    let marker = format!("{SESSION_MARKER}:{generation}:{}", chunks.len());
    if let Err(error) = root.set_password(&marker) {
        let cleanup_error = cleanup_chunks(&generation, chunks.len()).err();
        return Err(match cleanup_error {
            Some(cleanup_error) => format!(
                "No se pudo guardar la sesión en el almacén seguro: {error}; además, {cleanup_error}"
            ),
            None => format!("No se pudo guardar la sesión en el almacén seguro: {error}"),
        });
    }

    if let Some((previous_generation, previous_count)) = previous_chunks {
        cleanup_chunks(&previous_generation, previous_count)
            .map_err(|error| format!("La sesión se guardó, pero {error}"))?;
    }
    Ok(())
}

fn split_session(serialized: &str) -> Vec<&str> {
    let mut chunks = Vec::new();
    let mut chunk_start = 0;
    let mut chunk_units = 0;

    for (index, character) in serialized.char_indices() {
        let character_units = character.len_utf16();
        if chunk_units + character_units > SESSION_CHUNK_UTF16_LIMIT {
            chunks.push(&serialized[chunk_start..index]);
            chunk_start = index;
            chunk_units = 0;
        }
        chunk_units += character_units;
    }
    if chunk_start < serialized.len() {
        chunks.push(&serialized[chunk_start..]);
    }
    chunks
}

fn parse_session_marker(value: &str) -> Result<Option<(String, usize)>, String> {
    let Some(marker) = value.strip_prefix(&format!("{SESSION_MARKER}:")) else {
        return Ok(None);
    };
    let (generation, count) = marker
        .split_once(':')
        .ok_or_else(|| "La referencia a la sesión segura está dañada.".to_owned())?;
    let count = count
        .parse::<usize>()
        .ok()
        .filter(|count| (1..=MAX_SESSION_CHUNKS).contains(count))
        .ok_or_else(|| "La referencia a la sesión segura tiene un tamaño no válido.".to_owned())?;
    if generation.is_empty() || !generation.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return Err("La referencia a la sesión segura está dañada.".into());
    }
    Ok(Some((generation.to_owned(), count)))
}

fn cleanup_chunks(generation: &str, count: usize) -> Result<(), String> {
    let mut first_error = None;
    for index in 0..count {
        let result = chunk_entry(generation, index).and_then(|credential| {
            match credential.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(error) => Err(format!(
                    "No se pudo borrar un fragmento de la sesión: {error}"
                )),
            }
        });
        if let Err(error) = result {
            if first_error.is_none() {
                first_error = Some(error);
            }
        }
    }
    first_error.map_or(Ok(()), Err)
}

fn random_generation() -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(16)
        .map(char::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        parse_accounts, parse_session_marker, split_session, MAX_SESSION_CHUNKS,
        SESSION_CHUNK_UTF16_LIMIT, SESSION_MARKER,
    };

    const LEGACY_SESSION: &str = r#"{
        "account": {"username": "Alex", "uuid": "player-1"},
        "microsoft_refresh_token": "refresh",
        "microsoft_expires_at": 100,
        "minecraft_access_token": "access",
        "minecraft_expires_at": 100,
        "xuid": null
    }"#;

    #[test]
    fn session_chunks_reassemble_without_splitting_unicode() {
        let serialized = format!("{}{}", "é🪄".repeat(800), "token");
        let chunks = split_session(&serialized);

        assert!(chunks.len() > 1);
        assert!(chunks
            .iter()
            .all(|chunk| chunk.encode_utf16().count() <= SESSION_CHUNK_UTF16_LIMIT));
        assert_eq!(chunks.concat(), serialized);
    }

    #[test]
    fn session_marker_validates_generation_and_chunk_count() {
        assert_eq!(
            parse_session_marker(&format!("{SESSION_MARKER}:abc123:2")).unwrap(),
            Some(("abc123".to_owned(), 2))
        );
        assert!(parse_session_marker(&format!("{SESSION_MARKER}:abc123:0")).is_err());
        assert!(parse_session_marker(&format!(
            "{SESSION_MARKER}:abc123:{}",
            MAX_SESSION_CHUNKS + 1
        ))
        .is_err());
    }

    #[test]
    fn legacy_single_account_session_migrates_to_account_store() {
        let stored = parse_accounts(LEGACY_SESSION).unwrap();

        assert_eq!(stored.active_uuid.as_deref(), Some("player-1"));
        assert_eq!(stored.accounts.len(), 1);
        assert_eq!(stored.accounts[0].account_uuid(), "player-1");
    }

    #[test]
    fn account_store_preserves_multiple_accounts_and_selected_account() {
        let second_session = LEGACY_SESSION
            .replace("player-1", "player-2")
            .replace("Alex", "Steve");
        let serialized = format!(
            r#"{{"activeUuid":"player-2","accounts":[{},{}]}}"#,
            LEGACY_SESSION.trim().replace('\n', ""),
            second_session.trim().replace('\n', "")
        );
        let stored = parse_accounts(&serialized).unwrap();

        assert_eq!(stored.active_uuid.as_deref(), Some("player-2"));
        assert_eq!(stored.accounts.len(), 2);
        assert_eq!(stored.accounts[0].account_uuid(), "player-1");
        assert_eq!(stored.accounts[1].account_uuid(), "player-2");
    }

    #[test]
    fn account_store_rejects_an_unknown_active_account() {
        let serialized = format!(
            r#"{{"activeUuid":"missing","accounts":[{}]}}"#,
            LEGACY_SESSION.trim().replace('\n', "")
        );

        assert!(parse_accounts(&serialized).is_err());
    }
}
