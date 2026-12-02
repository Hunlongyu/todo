#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop;
mod model;
mod platform;
mod restart;
#[cfg(windows)]
mod tray;
mod ui;
#[cfg(test)]
mod ui_tests;
mod update;
mod update_http;
mod update_install;
#[cfg(windows)]
mod window_placement;

use cpui::{Appearance, Locale, Options};
use std::error::Error;

fn run() -> Result<(), Box<dyn Error>> {
    let start_hidden = std::env::args_os().skip(1).any(|arg| arg == "--startup");
    let directory = model::open_data_directory()?;
    let Some(instance) = platform::single_instance(&directory, !start_hidden)? else {
        return Ok(());
    };
    let store = directory.load_store()?;
    desktop::init(&directory, start_hidden)?;
    #[cfg(windows)]
    window_placement::init(&directory.path);
    let options = Options::new(ui::WINDOW_TITLE)
        .size(960, 680)
        .min_size(320, 320)
        .appearance(Appearance::Light)
        .theme(ui::theme())
        .locale(Locale::zh_cn());
    let restart = restart::Restart::new(&directory.path)?;
    let app = ui::TodoApp::new(store).with_restart(restart.clone());
    cpui::run(options, app)?;
    #[cfg(windows)]
    window_placement::save();
    drop(instance);
    restart.launch_if_requested()?;
    Ok(())
}

#[cfg(windows)]
fn report_startup_error(error: &dyn Error) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let message: Vec<u16> = error.to_string().encode_utf16().chain(Some(0)).collect();
    // Both strings remain alive until the dialog returns.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            windows_sys::w!("todo"),
            MB_OK | MB_ICONERROR,
        )
    };
}

fn main() -> std::process::ExitCode {
    if let Err(error) = run() {
        #[cfg(windows)]
        report_startup_error(error.as_ref());
        #[cfg(not(windows))]
        eprintln!("{error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}
