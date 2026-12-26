//! `metal-unfatigued.log`, next to the game: what the mod did this time.
use std::io::Write;
use std::sync::Mutex;
use unfatigued_core::release::NAME_AND_VERSION;

/// The mod's name and version, with a mark for builds that are not released:
/// `UNFATIGUED_TRIAL="trial 1" scripts/build.sh`.
pub fn version() -> String {
    let trial = option_env!("UNFATIGUED_TRIAL").unwrap_or_default();
    format!("{NAME_AND_VERSION} {trial}").trim_end().into()
}

static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

pub fn write(line: &str) {
    let Ok(mut file) = FILE.lock() else { return };
    if file.is_none() {
        *file = std::fs::File::create("metal-unfatigued.log").ok();
        if let Some(file) = file.as_mut() {
            let _ = writeln!(file, "{}", version());
        }
    }
    if let Some(file) = file.as_mut() {
        let _ = writeln!(file, "{line}");
    }
}
