mod admin_view;
mod chart_view;
mod connection_modal;
mod core_bridge;
mod diagram_view;
mod diff_view;
mod elasticsearch_view;
mod explain_view;
mod mongo_view;
mod mq_view;
mod object_browser;
mod quick_open;
mod redis_view;
mod right_dock;
mod settings_view;
mod structure_view;
mod transfer_view;
mod v1_settings;
mod welcome_view;
mod workspace;

use core_bridge::{DbxCoreGlobal, init_dbx_core, resolve_macos_data_dir};
use dbx_gpui_ui::DbxAssets;
use gpui::{
    App, Bounds, KeyBinding, Menu, MenuItem, OsAction, TitlebarOptions, WindowBounds,
    WindowOptions, actions, point, prelude::*, px, size,
};
use workspace::DbxWorkspace;

actions!(dbx_app, [Quit]);

fn install_macos_menus(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.on_action(|_: &Quit, cx| cx.quit());

    cx.set_menus(vec![
        Menu::new("DBX").items(vec![MenuItem::action("Quit DBX", Quit)]),
        Menu::new("Edit").items(vec![
            MenuItem::os_action("Undo", gpui::NoAction, OsAction::Undo),
            MenuItem::os_action("Redo", gpui::NoAction, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", gpui::NoAction, OsAction::Cut),
            MenuItem::os_action("Copy", gpui::NoAction, OsAction::Copy),
            MenuItem::os_action("Paste", gpui::NoAction, OsAction::Paste),
            MenuItem::os_action("Select All", gpui::NoAction, OsAction::SelectAll),
        ]),
    ]);
}

fn main() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    // Reuse DBX's roomier Tokio worker runtime (same stack size as dbx-data/src-tauri).
    let runtime = dbx_data::scheduled_backup::worker_runtime()
        .expect("Failed to initialize DBX Tokio worker runtime");
    let runtime_handle = runtime.handle().clone();

    let data_dir = resolve_macos_data_dir();
    let state = runtime
        .block_on(init_dbx_core(&data_dir))
        .expect("Failed to initialize dbx-core AppState");

    let v1_settings = runtime.block_on(v1_settings::load_v1_shared_settings(&state));

    // Keep the Tokio runtime alive for the full lifetime of the GPUI application.
    let _runtime = Box::leak(Box::new(runtime));

    gpui_platform::application()
        .with_assets(DbxAssets)
        .run(move |cx| {
            gpui_tokio::init_from_handle(cx, runtime_handle.clone());
            cx.set_global(DbxCoreGlobal {
                state: state.clone(),
                data_dir: data_dir.clone(),
            });

            cx.set_global(v1_settings::V1SettingsGlobal(v1_settings.clone()));

            dbx_gpui_ui::fonts::register_bundled_fonts(cx);
            gpui::set_webkit_antialiased_text(v1_settings.editor.font_smoothing);
            install_macos_menus(cx);

            let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
            let window_options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(760.0), px(600.0))),
                titlebar: Some(TitlebarOptions {
                    title: None,
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(16.0), px(15.5))),
                }),
                ..Default::default()
            };

            cx.open_window(window_options, |_window, cx| cx.new(DbxWorkspace::new))
                .expect("Failed to open DBX GPUI window");
            cx.activate(true);
        });
}
