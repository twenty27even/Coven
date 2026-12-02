//! Coven — Tauri backend.
//! Здесь собираем состояние приложения и регистрируем команды.

pub mod state;
pub mod agent_tools;
pub mod db;
pub mod commands;
pub mod permission_bridge;

use tauri::Manager;

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "coven=debug,info".into()),
        )
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let handle2 = handle.clone();
            let pending: permission_bridge::PendingMap =
                std::sync::Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new()));
            let pending_for_manage = pending.clone();

            // 1) init state (возвращает (Arc<AppState>, Receiver<AskRequest>))
            let (state, ask_rx) = tauri::async_runtime::block_on(async move {
                state::AppState::init(&handle).await.expect("init AppState")
            });
            app.manage(state);
            app.manage(pending_for_manage);

            // 2) permission bridge — принимает готовый Receiver, без AppState
            permission_bridge::spawn_bridge(handle2, ask_rx, pending);

            // 3) global hotkey — создаём в главном потоке, кладём в static (никогда не дропаем)
            match coven_hotkeys::HotkeyManager::install_emergency_stop() {
                Ok((mgr, _token)) => {
                    // mgr должен жить — «утечка» намеренная, живёт до конца процесса
                    std::mem::forget(mgr);
                    tracing::info!("emergency_stop hotkey registered (Ctrl+Alt+Esc)");
                }
                Err(e) => tracing::warn!("hotkey init failed: {e}"),
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::chat::send_message,
            commands::chat::delete_chat,
            commands::chat::stop_current,
            commands::chat::create_chat,
            commands::chat::list_chats,
            commands::chat::load_chat_messages,
            commands::graph::get_graph,
            commands::graph::save_graph,
            commands::graph::add_agent,
            commands::graph::update_agent,
            commands::graph::remove_agent,
            commands::models::list_models,
            commands::models::add_model,
            commands::models::update_model,
            commands::models::delete_model,
            commands::models::test_model,
            commands::models::fetch_local_models,
            commands::models::auto_setup_lmstudio,
            commands::memory::list_lessons,
            commands::memory::forget_lesson,
            commands::memory::list_facts,
            commands::skills::list_skills,
            commands::skills::add_skill,
            commands::skills::set_skill_auto_apply,
            commands::skills::delete_skill,
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::project::list_projects,
            commands::project::create_project,
            commands::project::update_project,
            commands::project::delete_project,
            commands::project::git_available,
            commands::custom_tools::list_custom_tools,
            commands::custom_tools::add_custom_tool,
            commands::custom_tools::delete_custom_tool,
            commands::custom_tools::set_custom_tool_enabled,
            commands::custom_tools::test_custom_tool,
            commands::permission::respond,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| match event {
            tauri::RunEvent::ExitRequested { .. } => tracing::warn!("run: exit requested"),
            tauri::RunEvent::Exit => tracing::warn!("run: exit"),
            tauri::RunEvent::WindowEvent { label, event, .. } => {
                tracing::debug!(window = %label, ?event, "run: window event");
            }
            _ => {}
        });
}