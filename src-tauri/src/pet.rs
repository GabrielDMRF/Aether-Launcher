use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::Manager;

const HUNGER_PER_HOUR: f64 = 4.0;
const THIRST_PER_HOUR: f64 = 6.0;
const ENERGY_PER_HOUR: f64 = 2.0;
const HAPPINESS_PER_HOUR: f64 = 3.0;

static PET_STATE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetNeeds {
    pub hunger: f64,
    pub thirst: f64,
    pub energy: f64,
    pub happiness: f64,
}

impl Default for PetNeeds {
    fn default() -> Self {
        Self {
            hunger: 100.0,
            thirst: 100.0,
            energy: 100.0,
            happiness: 100.0,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredPetState {
    needs: PetNeeds,
    last_updated_at: u64,
}

pub fn load(app: &tauri::AppHandle) -> Result<PetNeeds, String> {
    let _guard = PET_STATE_LOCK
        .lock()
        .map_err(|_| "No se pudo bloquear el estado de Artemis.".to_owned())?;
    let now = current_timestamp()?;
    let path = state_path(app)?;
    let backup = path.with_extension("json.bak");
    if !path.exists() && backup.exists() {
        fs::rename(&backup, &path)
            .map_err(|error| format!("No se pudo recuperar el estado de Artemis: {error}"))?;
    }
    let mut stored = match fs::read(&path) {
        Ok(contents) => serde_json::from_slice::<StoredPetState>(&contents)
            .map_err(|error| format!("El estado guardado de Artemis no es válido: {error}"))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => StoredPetState {
            needs: PetNeeds::default(),
            last_updated_at: now,
        },
        Err(error) => {
            return Err(format!("No se pudo leer el estado de Artemis: {error}"));
        }
    };

    validate_needs(&mut stored.needs)?;
    apply_offline_decay(
        &mut stored.needs,
        now.saturating_sub(stored.last_updated_at),
    );
    stored.last_updated_at = now;
    write_state(&path, &stored)?;
    Ok(stored.needs)
}

pub fn save(app: &tauri::AppHandle, mut needs: PetNeeds) -> Result<PetNeeds, String> {
    let _guard = PET_STATE_LOCK
        .lock()
        .map_err(|_| "No se pudo bloquear el estado de Artemis.".to_owned())?;
    validate_needs(&mut needs)?;
    let stored = StoredPetState {
        needs,
        last_updated_at: current_timestamp()?,
    };
    write_state(&state_path(app)?, &stored)?;
    Ok(needs)
}

fn state_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("No se pudo localizar la carpeta de datos: {error}"))?;
    Ok(app_data.join("artemis-state.json"))
}

fn current_timestamp() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|error| format!("No se pudo leer la hora del sistema: {error}"))
}

fn validate_needs(needs: &mut PetNeeds) -> Result<(), String> {
    let values = [
        &mut needs.hunger,
        &mut needs.thirst,
        &mut needs.energy,
        &mut needs.happiness,
    ];
    for value in values {
        if !value.is_finite() {
            return Err("El estado de Artemis contiene una necesidad no válida.".to_owned());
        }
        *value = value.clamp(0.0, 100.0);
    }
    Ok(())
}

fn apply_offline_decay(needs: &mut PetNeeds, elapsed_seconds: u64) {
    let elapsed_hours = elapsed_seconds as f64 / 3600.0;
    needs.hunger = (needs.hunger - HUNGER_PER_HOUR * elapsed_hours).max(0.0);
    needs.thirst = (needs.thirst - THIRST_PER_HOUR * elapsed_hours).max(0.0);
    needs.energy = (needs.energy - ENERGY_PER_HOUR * elapsed_hours).max(0.0);
    needs.happiness = (needs.happiness - HAPPINESS_PER_HOUR * elapsed_hours).max(0.0);
}

fn write_state(path: &PathBuf, state: &StoredPetState) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "No se pudo determinar la carpeta de Artemis.".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("No se pudo crear la carpeta de datos de Artemis: {error}"))?;
    let temporary = parent.join("artemis-state.json.tmp");
    let backup = path.with_extension("json.bak");
    let contents = serde_json::to_vec_pretty(state)
        .map_err(|error| format!("No se pudo preparar el estado de Artemis: {error}"))?;
    fs::write(&temporary, contents)
        .map_err(|error| format!("No se pudo preparar el guardado de Artemis: {error}"))?;
    if path.exists() {
        if backup.exists() {
            fs::remove_file(&backup).map_err(|error| {
                format!("No se pudo reemplazar el respaldo de Artemis: {error}")
            })?;
        }
        fs::rename(path, &backup)
            .map_err(|error| format!("No se pudo respaldar el estado de Artemis: {error}"))?;
    }
    if let Err(error) = fs::rename(&temporary, path) {
        if backup.exists() {
            let _ = fs::rename(&backup, path);
        }
        return Err(format!("No se pudo guardar el estado de Artemis: {error}"));
    }
    if backup.exists() {
        fs::remove_file(&backup)
            .map_err(|error| format!("No se pudo limpiar el respaldo de Artemis: {error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{apply_offline_decay, validate_needs, PetNeeds};

    #[test]
    fn offline_decay_is_proportional_to_elapsed_time() {
        let mut needs = PetNeeds::default();

        apply_offline_decay(&mut needs, 3_600);

        assert_eq!(needs.hunger, 96.0);
        assert_eq!(needs.thirst, 94.0);
        assert_eq!(needs.energy, 98.0);
        assert_eq!(needs.happiness, 97.0);
    }

    #[test]
    fn offline_decay_never_drops_needs_below_zero() {
        let mut needs = PetNeeds::default();

        apply_offline_decay(&mut needs, 100_000);

        assert_eq!(needs.hunger, 0.0);
        assert_eq!(needs.thirst, 0.0);
        assert!((needs.energy - 44.4444).abs() < 0.001);
        assert!((needs.happiness - 16.6667).abs() < 0.001);
    }

    #[test]
    fn saved_needs_are_clamped_to_the_supported_range() {
        let mut needs = PetNeeds {
            hunger: -1.0,
            thirst: 120.0,
            energy: 50.0,
            happiness: 100.0,
        };

        validate_needs(&mut needs).unwrap();

        assert_eq!(needs.hunger, 0.0);
        assert_eq!(needs.thirst, 100.0);
    }
}
