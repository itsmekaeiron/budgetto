//! Saving a copy of everything, and bringing one back.

use crate::commands::{code, using, Answer};
use crate::{view, Data};
use budgetto_core::*;
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

/// Here damage means the copy, not the records.
fn copy_code(e: Error) -> &'static str {
    match e {
        Error::NotABackup => "not_a_copy",
        Error::NewerVersion => "newer_version",
        e if e.is_damage() => "damaged_copy",
        _ => "copy_storage",
    }
}

#[derive(Serialize)]
pub struct Copy {
    name: String,
    /// daily, before_restore, before_update or own
    kind: &'static str,
    day: Option<String>,
    entries: i64,
    last_entry: Option<String>,
    total: view::Amount,
}

fn describe(file: &Path, day: Option<Date>, info: BackupInfo) -> Copy {
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    Copy {
        kind: match () {
            _ if day.is_some() => "daily",
            _ if name.starts_with("before-restore-") => "before_restore",
            _ if name.starts_with("before-update-") => "before_update",
            _ => "own",
        },
        name,
        day: day.map(|d| d.to_string()),
        entries: info.entries,
        last_entry: info.last_entry.map(|d| d.to_string()),
        total: info.total.into(),
    }
}

/// Tests choose a file this way, since a script cannot use the Windows dialog.
/// Released builds always ask.
fn chosen_by_test() -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        std::env::var_os("BUDGETTO_PICK").map(PathBuf::from)
    } else {
        None
    }
}

#[tauri::command(async)]
pub fn daily_copy(data: State<Data>, today: &str) -> Answer<()> {
    using(&data, today, |s, day| s.keep_daily_copy(day))
}

/// Asks where, then saves. Nothing comes back if the person changed their mind.
#[tauri::command(async)]
pub fn save_copy(window: WebviewWindow, data: State<Data>, today: &str) -> Answer<Option<view::Page>> {
    let day = Date::parse(today).map_err(code)?;
    let file = chosen_by_test().or_else(|| {
        let name = &window.app_handle().package_info().name;
        let ask = window.dialog().file().set_parent(&window).add_filter(name, &["db"]);
        ask.set_file_name(format!("{name} {day}.db")).blocking_save_file()?.into_path().ok()
    });
    let Some(file) = file else { return Ok(None) };
    using(&data, today, |s, day| Ok(s.back_up(&file, day)))?.map_err(copy_code)?;
    using(&data, today, |s, day| view::page(s, day)).map(Some)
}

/// Asks for a copy and says what is in it.
#[tauri::command(async)]
pub fn find_copy(window: WebviewWindow, data: State<Data>) -> Answer<Option<Copy>> {
    let file = chosen_by_test().or_else(|| {
        let name = &window.app_handle().package_info().name;
        let ask = window.dialog().file().set_parent(&window).add_filter(name, &["db"]);
        ask.blocking_pick_file()?.into_path().ok()
    });
    file.map(|f| inspect(&data, f, None)).transpose()
}

fn inspect(data: &Data, file: PathBuf, day: Option<Date>) -> Answer<Copy> {
    let info = Store::inspect_backup(&file).map_err(copy_code)?;
    let copy = describe(&file, day, info);
    *data.picked.lock().unwrap_or_else(|p| p.into_inner()) = Some(file);
    Ok(copy)
}

#[tauri::command(async)]
pub fn kept_copies(data: State<Data>) -> Vec<Copy> {
    Store::kept_copies(&data.path).into_iter().map(|c| describe(&c.file, c.day, c.info)).collect()
}

/// Chooses one of the kept copies by name. Only names from that list work.
#[tauri::command(async)]
pub fn look_at(data: State<Data>, name: &str) -> Answer<Copy> {
    let found = Store::kept_copies(&data.path).into_iter().find(|c| c.file.file_name().is_some_and(|n| n == name));
    let found = found.ok_or("copy_storage")?;
    inspect(&data, found.file, found.day)
}

#[derive(Serialize)]
pub struct Restored {
    page: view::Page,
    /// The kept copy of what was here before, to undo with.
    before: Option<String>,
}

/// Brings back the copy that was last looked at.
#[tauri::command(async)]
pub fn restore(data: State<Data>, today: &str) -> Answer<Restored> {
    let picked = data.picked.lock().unwrap_or_else(|p| p.into_inner()).take().ok_or("copy_storage")?;
    let before = {
        let mut slot = data.store.lock().unwrap_or_else(|p| p.into_inner());
        match slot.as_mut() {
            Some(store) => Some(store.restore(&picked).map_err(copy_code)?),
            None => {
                *slot = Some(Store::replace_damaged(&data.path, &picked).map_err(copy_code)?);
                None
            }
        }
    };
    let before = before.and_then(|f| Some(f.file_name()?.to_str()?.to_owned()));
    using(&data, today, view_page).map(|page| Restored { page, before })
}

fn view_page(s: &mut Store, day: Date) -> Result<view::Page> {
    view::page(s, day)
}
