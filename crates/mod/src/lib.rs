//! The `glide2x.dll` Metal Fatigue loads. It adjusts the running game, then
//! leaves all drawing to GlideVK, which is installed beside it as
//! `glidevk.dll`. No file of the game is changed, and every address is only
//! used after checking that this is the one known build.
#![cfg(all(windows, target_arch = "x86"))]

mod background;
mod camera;
mod crash;
mod game;
mod glide;
mod ground;
mod log;
mod mouse;
mod network;
mod particles;
mod report;
mod screen;
mod text;
mod units;
mod update;
mod watchdog;
mod win32;

/// Rust's prebuilt library refers to this, but Homebrew's MinGW has it under
/// another name. Panics abort here, so nothing ever unwinds.
#[cfg(target_env = "gnu")]
#[no_mangle]
extern "C" fn _Unwind_Resume() -> ! {
    std::process::abort()
}
