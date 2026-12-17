#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod buddy;
mod fish;
mod hydration;
mod i18n;
mod pack;
mod theme;
mod water;

fn main() -> eframe::Result {
    app::move_old_data();
    let lock = app::lock_file();
    if lock.as_ref().is_some_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock))) {
        // Already running: ask that copy to show up instead.
        app::request_show();
        return Ok(());
    }
    let saved = app::Saved::load();
    let options = eframe::NativeOptions {
        viewport: app::viewport(saved.as_ref(), app::icon()),
        renderer: eframe::Renderer::Glow,
        // KWin and other Wayland compositors don't let a window stay on top or pick its position;
        // under XWayland it can, so prefer X11 whenever it is available.
        #[cfg(target_os = "linux")]
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11 as _;
            if std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
                builder.with_x11();
            }
        })),
        // No Dock icon or Cmd-Tab entry: the buddy itself is the app.
        #[cfg(target_os = "macos")]
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS as _};
            builder.with_activation_policy(ActivationPolicy::Accessory);
        })),
        ..Default::default()
    };
    let result = eframe::run_native("sorbi", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, saved)))));
    drop(lock);
    result
}
