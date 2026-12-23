#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod auth;
mod content;
mod game;
mod instances;
mod pet;
mod screenshots;
mod skin_library;
mod system;
mod updater;

use tauri::AppHandle;

#[tauri::command]
async fn login_with_microsoft(client_id: String) -> Result<auth::PublicAccount, String> {
    auth::login(&client_id).await
}

#[tauri::command]
async fn get_saved_account(client_id: String) -> Result<Option<auth::PublicAccount>, String> {
    auth::saved_account(&client_id).await
}

#[tauri::command]
async fn get_saved_accounts(client_id: String) -> Result<auth::SavedAccounts, String> {
    auth::saved_accounts(&client_id).await
}

#[tauri::command]
async fn switch_microsoft_account(
    client_id: String,
    account_uuid: String,
) -> Result<auth::PublicAccount, String> {
    auth::switch_account(&client_id, &account_uuid).await
}

#[tauri::command]
async fn upload_skin(
    client_id: String,
    skin_base64: String,
    variant: String,
) -> Result<auth::PublicAccount, String> {
    auth::upload_skin(&client_id, &skin_base64, &variant).await
}

#[tauri::command]
async fn set_skin_model(client_id: String, variant: String) -> Result<auth::PublicAccount, String> {
    auth::set_skin_variant(&client_id, &variant).await
}

#[tauri::command]
async fn refresh_minecraft_profile(client_id: String) -> Result<auth::PublicAccount, String> {
    auth::refresh_profile(&client_id).await
}

#[tauri::command]
async fn set_active_cape(
    client_id: String,
    cape_id: Option<String>,
) -> Result<auth::PublicAccount, String> {
    auth::set_active_cape(&client_id, cape_id.as_deref()).await
}

#[tauri::command]
fn list_skin_library(
    app: AppHandle,
    active_texture_url: Option<String>,
) -> Result<Vec<skin_library::SkinLibraryEntry>, String> {
    skin_library::list(&app, active_texture_url.as_deref())
}

#[tauri::command]
fn save_skin_to_library(
    app: AppHandle,
    name: String,
    image_base64: String,
) -> Result<skin_library::SkinLibraryEntry, String> {
    skin_library::save(&app, &name, &image_base64)
}

#[tauri::command]
async fn import_skin_from_username(
    app: AppHandle,
    name: String,
    username: String,
) -> Result<skin_library::SkinLibraryEntry, String> {
    skin_library::import_from_username(&app, &name, &username).await
}

#[tauri::command]
fn rename_skin_in_library(app: AppHandle, skin_id: String, name: String) -> Result<(), String> {
    skin_library::rename(&app, &skin_id, &name)
}

#[tauri::command]
fn delete_skin_from_library(app: AppHandle, skin_id: String) -> Result<(), String> {
    skin_library::delete(&app, &skin_id)
}

#[tauri::command]
fn mark_skin_active(app: AppHandle, skin_id: String, texture_url: String) -> Result<(), String> {
    skin_library::mark_active(&app, &skin_id, &texture_url)
}

#[tauri::command]
fn logout() -> Result<(), String> {
    auth::logout()
}

#[tauri::command]
fn load_pet_needs(app: AppHandle) -> Result<pet::PetNeeds, String> {
    pet::load(&app)
}

#[tauri::command]
fn save_pet_needs(app: AppHandle, needs: pet::PetNeeds) -> Result<pet::PetNeeds, String> {
    pet::save(&app, needs)
}

#[tauri::command]
async fn list_game_versions() -> Result<Vec<game::GameVersion>, String> {
    game::list_versions().await
}

#[tauri::command]
async fn is_game_version_installed(app: AppHandle, version_id: String) -> Result<bool, String> {
    game::version_is_installed(&app, &version_id).await
}

#[tauri::command]
async fn install_vanilla(
    app: AppHandle,
    version_id: String,
) -> Result<game::InstallResult, String> {
    game::install_vanilla(&app, &version_id).await
}

#[tauri::command]
async fn launch_vanilla(
    app: AppHandle,
    version_id: String,
    client_id: String,
) -> Result<game::LaunchResult, String> {
    let credentials = auth::launch_credentials(&client_id).await?;
    game::launch_vanilla(&app, &version_id, &client_id, credentials).await
}

#[tauri::command]
fn list_instances(app: AppHandle) -> Result<Vec<instances::GameInstance>, String> {
    instances::list(&app)
}

#[tauri::command]
fn create_instance(
    app: AppHandle,
    name: String,
    version_id: String,
    ram_mb: u32,
    jvm_args: Vec<String>,
    cover_id: String,
    cover_image_base64: Option<String>,
    cover_accent: Option<String>,
) -> Result<instances::GameInstance, String> {
    instances::create(
        &app,
        &name,
        &version_id,
        ram_mb,
        jvm_args,
        &cover_id,
        cover_image_base64.as_deref(),
        cover_accent.as_deref(),
    )
}

#[tauri::command]
fn update_instance(
    app: AppHandle,
    instance_id: String,
    name: String,
    version_id: String,
    ram_mb: u32,
    jvm_args: Vec<String>,
    cover_id: Option<String>,
    cover_image_base64: Option<String>,
    cover_accent: Option<String>,
) -> Result<instances::GameInstance, String> {
    instances::update(
        &app,
        &instance_id,
        &name,
        &version_id,
        ram_mb,
        jvm_args,
        cover_id.as_deref(),
        cover_image_base64.as_deref(),
        cover_accent.as_deref(),
    )
}

#[tauri::command]
fn set_instance_java_path(
    app: AppHandle,
    instance_id: String,
    java_path: Option<String>,
) -> Result<instances::GameInstance, String> {
    instances::set_java_path(&app, &instance_id, java_path.as_deref())
}

#[tauri::command]
fn clear_instance_loader(
    app: AppHandle,
    instance_id: String,
) -> Result<instances::GameInstance, String> {
    instances::clear_loader(&app, &instance_id)
}

#[tauri::command]
fn open_instance_folder(app: AppHandle, instance_id: String) -> Result<(), String> {
    let instance = instances::get(&app, &instance_id)?;
    open::that_detached(instance.game_directory)
        .map_err(|error| format!("No se pudo abrir la carpeta de la instancia: {error}"))
}

#[tauri::command]
fn clone_instance(
    app: AppHandle,
    instance_id: String,
    name: String,
    version_id: String,
    ram_mb: u32,
    jvm_args: Vec<String>,
    cover_id: String,
    cover_image_base64: Option<String>,
    cover_accent: Option<String>,
) -> Result<instances::GameInstance, String> {
    instances::clone_instance(
        &app,
        &instance_id,
        &name,
        &version_id,
        ram_mb,
        jvm_args,
        &cover_id,
        cover_image_base64.as_deref(),
        cover_accent.as_deref(),
    )
}

#[tauri::command]
fn delete_instance(app: AppHandle, instance_id: String) -> Result<(), String> {
    instances::delete(&app, &instance_id)
}

#[tauri::command]
async fn list_loader_versions(
    loader: String,
    minecraft_version: String,
) -> Result<Vec<content::LoaderVersion>, String> {
    content::list_loader_versions(&loader, &minecraft_version).await
}

#[tauri::command]
async fn get_java_news() -> Result<Vec<content::JavaNewsItem>, String> {
    content::java_news().await
}

#[tauri::command]
async fn get_java_news_details(content_path: String) -> Result<String, String> {
    content::java_news_details(&content_path).await
}

#[tauri::command]
async fn list_screenshots(
    app: AppHandle,
    instance_id: String,
) -> Result<Vec<screenshots::ScreenshotInfo>, String> {
    screenshots::list(&app, &instance_id).await
}

#[tauri::command]
async fn read_screenshot(
    app: AppHandle,
    instance_id: String,
    filename: String,
) -> Result<screenshots::ScreenshotImage, String> {
    screenshots::read(&app, &instance_id, &filename).await
}

#[tauri::command]
fn open_skin_management() -> Result<(), String> {
    open::that_detached("https://www.minecraft.net/msaprofile/mygames/editskin")
        .map_err(|error| format!("No se pudo abrir la gestión oficial de skins: {error}"))
}

#[tauri::command]
fn open_namemc_search(username: String) -> Result<(), String> {
    let username = username.trim();
    if !(3..=16).contains(&username.len())
        || !username
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err("Escribe un nombre de jugador válido antes de abrir NameMC.".into());
    }
    open::that_detached(format!("https://namemc.com/search?q={username}"))
        .map_err(|error| format!("No se pudo abrir NameMC: {error}"))
}

#[tauri::command]
async fn search_mods(
    source: String,
    query: String,
    minecraft_version: String,
    loader: Option<String>,
    project_type: String,
) -> Result<Vec<content::ModSearchResult>, String> {
    content::search_mods(
        &source,
        &query,
        &minecraft_version,
        loader.as_deref(),
        &project_type,
    )
    .await
}

#[tauri::command]
async fn list_mod_versions(
    source: String,
    project_id: String,
    minecraft_version: String,
    loader: Option<String>,
    project_type: String,
) -> Result<Vec<content::ModVersion>, String> {
    content::list_mod_versions(
        &source,
        &project_id,
        &minecraft_version,
        loader.as_deref(),
        &project_type,
    )
    .await
}

#[tauri::command]
async fn install_mod(
    app: AppHandle,
    instance_id: String,
    source: String,
    project_id: String,
    minecraft_version: String,
    loader: Option<String>,
    version_id: Option<String>,
    icon_url: Option<String>,
) -> Result<String, String> {
    content::install_mod(
        &app,
        &instance_id,
        &source,
        &project_id,
        &minecraft_version,
        loader.as_deref(),
        version_id.as_deref(),
        icon_url.as_deref(),
    )
    .await
}

#[tauri::command]
async fn install_resource_pack(
    app: AppHandle,
    instance_id: String,
    project_id: String,
    minecraft_version: String,
    version_id: String,
) -> Result<String, String> {
    content::install_resource_pack(
        &app,
        &instance_id,
        &project_id,
        &minecraft_version,
        &version_id,
    )
    .await
}

#[tauri::command]
async fn update_installed_mods(app: AppHandle, instance_id: String) -> Result<String, String> {
    content::update_installed_mods(&app, &instance_id).await
}

#[tauri::command]
async fn install_modpack(
    app: AppHandle,
    instance_id: String,
    source: String,
    project_id: String,
    loader: String,
) -> Result<content::ModpackInstallResult, String> {
    content::install_modpack(&app, &instance_id, &source, &project_id, &loader).await
}

#[tauri::command]
async fn list_installed_mods(
    app: AppHandle,
    instance_id: String,
) -> Result<Vec<content::InstalledMod>, String> {
    content::list_installed_mods(&app, &instance_id).await
}

#[tauri::command]
async fn list_installed_resource_packs(
    app: AppHandle,
    instance_id: String,
) -> Result<Vec<content::InstalledResourcePack>, String> {
    content::list_installed_resource_packs(&app, &instance_id).await
}

#[tauri::command]
async fn set_mod_enabled(
    app: AppHandle,
    instance_id: String,
    filename: String,
    enabled: bool,
) -> Result<(), String> {
    content::set_mod_enabled(&app, &instance_id, &filename, enabled).await
}

#[tauri::command]
async fn remove_mod(app: AppHandle, instance_id: String, filename: String) -> Result<(), String> {
    content::remove_mod(&app, &instance_id, &filename).await
}

#[tauri::command]
async fn remove_resource_pack(
    app: AppHandle,
    instance_id: String,
    filename: String,
) -> Result<(), String> {
    content::remove_resource_pack(&app, &instance_id, &filename).await
}

#[tauri::command]
async fn is_instance_installed(app: AppHandle, instance_id: String) -> Result<bool, String> {
    let instance = instances::get(&app, &instance_id)?;
    let version_id = instance
        .loader_profile_id
        .as_deref()
        .unwrap_or(&instance.version_id);
    game::version_is_installed(&app, version_id).await
}

#[tauri::command]
async fn install_instance(
    app: AppHandle,
    instance_id: String,
) -> Result<game::InstallResult, String> {
    let instance = instances::get(&app, &instance_id)?;
    if let (Some(loader), Some(loader_version), Some(_profile_id)) = (
        instance.loader.as_deref(),
        instance.loader_version.as_deref(),
        instance.loader_profile_id.as_deref(),
    ) {
        return game::install_loader(&app, &instance_id, loader, loader_version).await;
    }
    game::install_vanilla(&app, &instance.version_id).await
}

#[tauri::command]
async fn install_loader(
    app: AppHandle,
    instance_id: String,
    loader: String,
    loader_version: String,
) -> Result<instances::GameInstance, String> {
    game::install_loader(&app, &instance_id, &loader, &loader_version).await?;
    instances::get(&app, &instance_id)
}

#[tauri::command]
async fn launch_instance(
    app: AppHandle,
    instance_id: String,
    client_id: String,
) -> Result<game::LaunchResult, String> {
    let instance = instances::get(&app, &instance_id)?;
    let credentials = auth::launch_credentials(&client_id).await?;
    game::launch_instance(&app, &instance, &client_id, credentials).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            #[cfg(target_os = "windows")]
            {
                use tauri::Manager;

                let window = app.get_webview_window("main").ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "Aether Launcher main window was not created",
                    )
                })?;
                let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png"))?;
                window.set_icon(icon)?;
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            login_with_microsoft,
            get_saved_account,
            get_saved_accounts,
            switch_microsoft_account,
            upload_skin,
            set_skin_model,
            refresh_minecraft_profile,
            set_active_cape,
            list_skin_library,
            save_skin_to_library,
            import_skin_from_username,
            rename_skin_in_library,
            delete_skin_from_library,
            mark_skin_active,
            logout,
            load_pet_needs,
            save_pet_needs,
            list_game_versions,
            is_game_version_installed,
            install_vanilla,
            launch_vanilla,
            list_instances,
            create_instance,
            update_instance,
            set_instance_java_path,
            clear_instance_loader,
            open_instance_folder,
            clone_instance,
            delete_instance,
            list_loader_versions,
            get_java_news,
            get_java_news_details,
            list_screenshots,
            read_screenshot,
            open_skin_management,
            open_namemc_search,
            install_loader,
            search_mods,
            list_mod_versions,
            install_mod,
            install_resource_pack,
            update_installed_mods,
            install_modpack,
            list_installed_mods,
            list_installed_resource_packs,
            set_mod_enabled,
            remove_mod,
            remove_resource_pack,
            is_instance_installed,
            install_instance,
            launch_instance,
            updater::check_launcher_update,
            updater::install_launcher_update,
            updater::list_launcher_releases
        ])
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .run(tauri::generate_context!())
        .expect("error while running Aether Launcher");
}

fn main() {
    run();
}
