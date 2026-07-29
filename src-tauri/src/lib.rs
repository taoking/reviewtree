mod db;
mod domain;
mod import_export;
mod models;
mod services;

use services::AppState;
use std::fs;
use tauri::{Manager, State};

fn command_error<T>(result: Result<T, String>) -> Result<T, String> {
    result
}

#[tauri::command]
fn bootstrap(state: State<'_, AppState>) -> Result<models::BootstrapData, String> { command_error(services::bootstrap(&state)) }

#[tauri::command]
fn create_node(state: State<'_, AppState>, input: models::CreateNodeInput) -> Result<models::Node, String> { command_error(services::create_node(&state, input)) }

#[tauri::command]
fn update_node(state: State<'_, AppState>, input: models::UpdateNodeInput) -> Result<models::Node, String> { command_error(services::update_node(&state, input)) }

#[tauri::command]
fn move_node(state: State<'_, AppState>, input: models::MoveNodeInput) -> Result<(), String> { command_error(services::move_node(&state, input)) }

#[tauri::command]
fn delete_node(state: State<'_, AppState>, id: String) -> Result<String, String> { command_error(services::delete_node(&state, &id)) }

#[tauri::command]
fn delete_summary(state: State<'_, AppState>, id: String) -> Result<(usize, usize, i64), String> { command_error(services::delete_summary(&state, &id)) }

#[tauri::command]
fn search_nodes(state: State<'_, AppState>, query: String) -> Result<Vec<models::SearchResult>, String> { command_error(services::search_nodes(&state, &query)) }

#[tauri::command]
fn start_timer(state: State<'_, AppState>, node_id: String) -> Result<models::ActiveTimer, String> { command_error(services::start_timer(&state, &node_id)) }

#[tauri::command]
fn stop_timer(state: State<'_, AppState>, input: models::StopTimerInput) -> Result<models::StudySession, String> { command_error(services::stop_timer(&state, input)) }

#[tauri::command]
fn discard_timer(state: State<'_, AppState>) -> Result<(), String> { command_error(services::discard_timer(&state)) }

#[tauri::command]
fn create_manual_session(state: State<'_, AppState>, input: models::ManualSessionInput) -> Result<models::StudySession, String> { command_error(services::create_manual_session(&state, input)) }

#[tauri::command]
fn export_json(state: State<'_, AppState>) -> Result<String, String> { command_error(services::export_json(&state)) }

#[tauri::command]
fn export_markdown(state: State<'_, AppState>) -> Result<String, String> { command_error(services::export_markdown(&state)) }

#[tauri::command]
fn export_csv(state: State<'_, AppState>) -> Result<String, String> { command_error(services::export_csv(&state)) }

#[tauri::command]
fn create_backup(state: State<'_, AppState>) -> Result<String, String> { command_error(services::create_protection_backup(&state, "backup")) }

#[tauri::command]
fn preview_import(state: State<'_, AppState>, format: String, content: String) -> Result<models::ImportPreview, String> { command_error(services::preview_import(&state, &format, &content)) }

#[tauri::command]
fn run_import(state: State<'_, AppState>, input: models::ImportRequest) -> Result<models::ImportResult, String> { command_error(services::run_import(&state, input)) }

#[tauri::command]
fn write_export_file(path: String, content: String) -> Result<(), String> { command_error(services::write_export_file(&path, &content)) }

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data = app.path().app_data_dir().map_err(|error| format!("无法确定应用数据目录：{error}"))?;
            let backup_path = app_data.join("backups");
            let log_path = app_data.join("logs");
            fs::create_dir_all(&app_data).map_err(|error| format!("无法创建应用数据目录：{error}"))?;
            fs::create_dir_all(&backup_path).map_err(|error| format!("无法创建备份目录：{error}"))?;
            fs::create_dir_all(&log_path).map_err(|error| format!("无法创建日志目录：{error}"))?;
            let database_path = app_data.join("reviewtree.sqlite3");
            if database_path.exists() {
                let migration_backup = backup_path.join(format!("reviewtree-before-migration-{}.sqlite3", chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f")));
                db::copy_database(&database_path, &migration_backup)?;
            }
            db::migrate(&database_path)?;
            app.manage(AppState { database_path, backup_path, log_path });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap, create_node, update_node, move_node, delete_node, delete_summary, search_nodes,
            start_timer, stop_timer, discard_timer, create_manual_session, export_json, export_markdown,
            export_csv, create_backup, preview_import, run_import, write_export_file
        ])
        .run(tauri::generate_context!())
        .expect("运行 ReviewTree 时发生不可恢复的错误");
}
