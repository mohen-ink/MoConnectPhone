#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adb;
mod args;
mod commands;
mod core;
#[cfg(target_os = "macos")]
mod mdns_macos;
mod model;
mod pairing;
mod process;
mod runtime;
mod session;
mod updater;

use core::Core;
use std::sync::Arc;
use tauri::{menu::{Menu, MenuItem}, tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent}, Manager};
#[cfg(target_os = "macos")]
use tauri::menu::{MenuBuilder, PredefinedMenuItem, SubmenuBuilder};

fn show_main(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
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
            #[cfg(target_os = "macos")]
            {
                let quit = MenuItem::with_id(app, "quit-app", "退出 MoConnect", true, Some("CmdOrCtrl+Q"))?;
                let app_submenu = SubmenuBuilder::new(app, "MoConnect")
                    .about(None)
                    .separator()
                    .hide()
                    .hide_others()
                    .show_all()
                    .separator()
                    .item(&quit)
                    .build()?;
                let edit_submenu = SubmenuBuilder::new(app, "编辑")
                    .undo()
                    .redo()
                    .separator()
                    .cut()
                    .copy()
                    .paste()
                    .select_all()
                    .build()?;
                let window_submenu = SubmenuBuilder::new(app, "窗口")
                    .minimize()
                    .item(&PredefinedMenuItem::close_window(app, Some("关闭窗口"))?)
                    .build()?;
                let app_menu = MenuBuilder::new(app)
                    .items(&[&app_submenu, &edit_submenu, &window_submenu])
                    .build()?;
                app.set_menu(app_menu)?;
            }
            let show = MenuItem::with_id(app, "show", "打开 MoConnect", true, None::<&str>)?;
            let stop = MenuItem::with_id(app, "stop", "结束全部投屏与录制", true, None::<&str>)?;
            let exit = MenuItem::with_id(app, "exit", "退出 MoConnect", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &stop, &exit])?;
            let mut tray = TrayIconBuilder::with_id("main-tray")
                .tooltip("MoConnect · 投屏与录制")
                .menu(&menu)
                .show_menu_on_left_click(cfg!(target_os = "macos"))
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => show_main(app),
                    "stop" => commands::stop_all_sessions(app.state::<Arc<Core>>(), app.clone()),
                    "exit" => commands::shutdown(app.clone()),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if !cfg!(target_os = "macos") {
                        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                            show_main(tray.app_handle());
                        }
                    }
                });
            #[cfg(target_os = "macos")]
            {
                let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray-template.png"))?;
                tray = tray.icon(icon).icon_as_template(true);
            }
            #[cfg(not(target_os = "macos"))]
            if let Some(icon) = app.default_window_icon() { tray = tray.icon(icon.clone()); }
            tray.build(app)?;
            adb::watch(core, app.handle().clone());
            Ok(())
        })
        .on_menu_event(|app, event| {
            if event.id().as_ref() == "quit-app" {
                commands::shutdown(app.clone());
            }
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let core = app.state::<Arc<Core>>();
                api.prevent_close();
                let close_to_tray = core.store.lock().unwrap().settings.close_to_tray;
                if close_to_tray {
                    let _ = window.hide();
                    #[cfg(target_os = "macos")]
                    let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                }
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
            commands::recording_directory, commands::reveal_recording,
            commands::third_party_licenses, commands::stop_session, commands::stop_all_sessions,
            commands::query_device, commands::clear_logs, commands::export_logs, commands::exit_app,
            commands::test_update_proxy, commands::check_update, commands::install_update,
        ])
        .build(tauri::generate_context!())
        .expect("MoConnect 无法初始化，请检查运行时及配置目录");
    app.run(|app, event| match event {
        tauri::RunEvent::Exit => {
            let core = app.state::<Arc<Core>>();
            core.shutting_down.store(true, std::sync::atomic::Ordering::SeqCst);
            core.stop_all();
            core.cleanup_owned_adb();
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { has_visible_windows, .. } => {
            if !has_visible_windows { show_main(app); }
        }
        _ => {}
    });
}
