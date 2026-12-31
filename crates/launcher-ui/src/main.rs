#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod assets;
mod state;
mod text_input;
mod theme;
mod views;
#[cfg(target_os = "windows")]
mod windows_login_helper;

use app::LauncherApp;
use assets::EmbeddedAssets;
use gpui::{
    App, AppContext, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use launcher_core::LibraryStore;
use tracing_subscriber::EnvFilter;

fn main() {
    #[cfg(target_os = "windows")]
    if let Some(code) = windows_login_helper::run_if_requested() {
        std::process::exit(code);
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let start_fullscreen = LibraryStore::open_default()
        .map(|s| s.config().display.fullscreen)
        .unwrap_or(true);

    gpui_platform::application()
        .with_assets(EmbeddedAssets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let _ = cx.text_system().add_fonts(vec![std::borrow::Cow::Borrowed(
                include_bytes!("../../../assets/fonts/Sora.ttf"),
            )]);

            let restore_bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
            let window_bounds = if start_fullscreen {
                WindowBounds::Fullscreen(restore_bounds)
            } else {
                WindowBounds::Windowed(restore_bounds)
            };

            let titlebar = if cfg!(target_os = "windows") {
                Some(TitlebarOptions {
                    title: Some("Kova Launcher".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                })
            } else {
                None
            };

            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(window_bounds),
                    window_min_size: Some(size(px(1280.0), px(800.0))),
                    titlebar,
                    ..Default::default()
                },
                |window, cx| cx.new(|cx| LauncherApp::new(window, cx)),
            );

            cx.spawn(async move |cx| {
                if let Err(err) = opening.await {
                    tracing::error!("Failed to open launcher window: {err}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
