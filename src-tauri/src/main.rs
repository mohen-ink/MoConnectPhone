#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adb;
mod args;
mod commands;
mod core;
mod model;
mod pairing;
mod runtime;
mod session;

use core::Core;
use std::sync::Arc;
use tauri::{menu::{Menu, MenuItem}, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}, Manager};

fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .setup(|app| {
            let runtime = runtime::Runtime::locate(app.handle());
            let data = app.path().app_config_dir()?;
            let core = Core::load(runtime, data).map_err(std::io::Error::other)?;
            app.manage(core.clone());
            let show = MenuItem::with_id(app, "show", "打开 MoConnect", true, None::<&str>)?;
            let stop = MenuItem::with_id(app, "stop", "停止所有投屏 / 音频会话", true, None::<&str>)?;
            let exit = MenuItem::with_id(app, "exit", "退出 MoConnect", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &stop, &exit])?;
            let mut tray = TrayIconBuilder::with_id("main-tray")
                .tooltip("MoConnect · Android 投屏与音频")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => show_main(app),
                    "stop" => {
                        let core = app.state::<Arc<Core>>();
                        for (_, tx) in core.stops.lock().unwrap().drain() { let _ = tx.send(()); }
                    }
                    "exit" => commands::shutdown(app.clone()),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        show_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() { tray = tray.icon(icon.clone()); }
            tray.build(app)?;
            adb::watch(core, app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let core = app.state::<Arc<Core>>();
                api.prevent_close();
                if core.store.lock().unwrap().settings.close_to_tray { let _ = window.hide(); }
                else { commands::shutdown(app.clone()); }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::snapshot, commands::runtime_info, commands::refresh_devices,
            commands::connect_device, commands::disconnect_device, commands::pair_device,
            commands::begin_pairing, commands::pairing_progress, commands::cancel_pairing,
            commands::mdns_services, commands::usb_to_wifi, commands::save_profile,
            commands::delete_profile, commands::reset_profiles, commands::forget_device,
            commands::save_settings, commands::preview_profile, commands::start_session,
            commands::stop_session, commands::stop_all_sessions, commands::query_device,
            commands::clear_logs, commands::export_logs, commands::exit_app,
        ])
        .build(tauri::generate_context!())
        .expect("MoConnect 无法初始化，请检查运行时及配置目录");
    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event { app.state::<Arc<Core>>().stop_all(); }
    });
}