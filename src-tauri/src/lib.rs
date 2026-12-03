use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::str::FromStr;
use tauri::Manager;

#[tauri::command]
fn desktop_runtime() -> RuntimeInfo {
    RuntimeInfo {
        app_name: "SpotLifetime".to_owned(),
        storage: "sqlite".to_owned(),
        mode: "local-first".to_owned(),
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeInfo {
    app_name: String,
    storage: String,
    mode: String,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data)?;
            let database_path = app_data.join("spotlifetime.sqlite");
            let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", database_path.display()))?
                .create_if_missing(true);
            let database = tauri::async_runtime::block_on(async move {
                let pool = SqlitePoolOptions::new().max_connections(5).connect_with(options).await?;
                sqlx::query("CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)")
                    .execute(&pool).await?;
                Ok::<_, sqlx::Error>(pool)
            })?;
            app.manage(database);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![desktop_runtime])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
