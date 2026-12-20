//! Starting with Windows: one value under the current user's Run key, never anything that needs admin.

use winreg::{RegKey, enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE}};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "PlanTracker";
pub const FLAG: &str = "--autostart";

fn command() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(format!("\"{}\" {FLAG}", exe.display()))
}

/// On only when the entry starts this very program; a folder that moved counts as off.
pub fn enabled() -> bool {
    let stored = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN, KEY_READ).and_then(|key| key.get_value::<String, _>(VALUE));
    stored.ok().zip(command().ok()).is_some_and(|(stored, wanted)| stored == wanted)
}

pub fn set(on: bool) -> Result<(), String> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN, KEY_SET_VALUE).map_err(|e| e.to_string())?;
    if on {
        key.set_value(VALUE, &command()?).map_err(|e| e.to_string())
    } else {
        match key.delete_value(VALUE) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

/// Started at sign-in: work in the program's own folder (where `data` is) and give the console window back.
pub fn settle() {
    if let Some(folder) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(ToOwned::to_owned)) {
        let _ = std::env::set_current_dir(folder);
    }
    // SAFETY: FreeConsole has no preconditions; failing only means there was no console.
    unsafe {
        let _ = windows::Win32::System::Console::FreeConsole();
    }
}
