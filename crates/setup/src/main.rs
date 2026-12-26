//! Metal Unfatigued Setup: one window to install the mod together with
//! GlideVK, change its settings, and remove both.
//!
//! `/install FOLDER` and `/remove FOLDER` do the same without a window, and
//! exit with 0 if it worked. `update.rs` has the other two.
#![windows_subsystem = "windows"]

#[cfg(all(windows, target_arch = "x86"))]
mod update;
#[cfg(all(windows, target_arch = "x86"))]
mod window;

#[cfg(all(windows, target_arch = "x86"))]
fn main() {
    use std::path::Path;
    use unfatigued_core::install;
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let [action, folder] = arguments.as_slice() else {
        window::show();
        return;
    };
    let folder = Path::new(folder);
    let this = window::this_program();
    let files = window::files(&this);
    let result = match action.to_str() {
        Some("/install") => install::install(folder, &files, &install::settings(folder)),
        Some("/remove") => install::remove(folder),
        Some("/update") => {
            update::start(folder.to_str().and_then(|id| id.parse().ok()).unwrap_or(0));
            return;
        }
        Some("/finish") => {
            update::finish(folder, &files);
            return;
        }
        _ => std::process::exit(2),
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(not(all(windows, target_arch = "x86")))]
fn main() {}

/// See the same function in `unfatigued-mod`.
#[cfg(all(windows, target_env = "gnu"))]
#[no_mangle]
extern "C" fn _Unwind_Resume() -> ! {
    std::process::abort()
}
