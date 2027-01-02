#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod copies;
mod view;

use budgetto_core::Store;
use std::{path::PathBuf, sync::Mutex};
use tauri::{Manager, WindowEvent};

/// The open data file, or nothing if it could not be opened (the page then says so).
pub struct Data {
    path: PathBuf,
    store: Mutex<Option<Store>>,
    /// The copy being looked at. Paths stay on this side; the page never sees or sends one.
    picked: Mutex<Option<PathBuf>>,
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let mut dir = app.path().app_data_dir()?;
            // Tests use their own folder. Released builds ignore this.
            if cfg!(debug_assertions) {
                if let Some(d) = std::env::var_os("BUDGETTO_DATA") {
                    dir = d.into();
                }
            }
            app.manage(Data { path: dir.join("data.db"), store: Mutex::new(None), picked: Mutex::new(None) });
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::Destroyed = e {
                w.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::ready,
            commands::page,
            commands::payday_preview,
            commands::set_up,
            commands::spend,
            commands::add_bill,
            commands::salary,
            commands::pay_bill,
            commands::caught_by_check,
            commands::undo,
            commands::add_account,
            commands::rename_account,
            commands::remove_account,
            commands::change_payday,
            copies::daily_copy,
            copies::save_copy,
            copies::find_copy,
            copies::kept_copies,
            copies::look_at,
            copies::restore,
            commands::receive,
            commands::move_money,
            commands::entry,
            commands::change_entry,
            commands::delete_entry,
            commands::explain,
            commands::change_bill,
            commands::delete_bill,
            commands::look_into,
            commands::check_balances,
            commands::draft,
            commands::keep_draft,
        ])
        .run(tauri::generate_context!())
        .expect("the window could not be opened");
}
