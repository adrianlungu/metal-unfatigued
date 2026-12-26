//! Starts the Setup beside the game, which looks for a newer version.
use crate::log;
use std::process::Command;
use std::sync::Once;
use unfatigued_core::release::SETUP;

pub fn look() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let program = std::env::current_exe().unwrap_or_default();
        let setup = program.with_file_name(SETUP);
        let started = Command::new(setup)
            .arg("/update")
            .arg(std::process::id().to_string())
            .spawn();
        if let Err(error) = started {
            log::write(&format!("update: {SETUP} does not start ({error})"));
        }
    });
}
