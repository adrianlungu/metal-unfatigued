//! `metal-unfatigued.log`, next to the game: what the mod did this time.
use std::io::Write;
use std::sync::Mutex;

static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

pub fn write(line: &str) {
    let Ok(mut file) = FILE.lock() else { return };
    if file.is_none() {
        *file = std::fs::File::create("metal-unfatigued.log").ok();
        if let Some(file) = file.as_mut() {
            let _ = writeln!(file, "Metal Unfatigued {}", env!("CARGO_PKG_VERSION"));
        }
    }
    if let Some(file) = file.as_mut() {
        let _ = writeln!(file, "{line}");
    }
}
