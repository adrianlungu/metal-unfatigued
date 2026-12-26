//! Updating by itself. The mod starts the Setup beside the game with
//! `/update PID`. If GitHub has a newer Setup, that is fetched, and run with
//! `/finish FOLDER` once the game has ended.
use crate::window;
use core::ffi::c_void;
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use unfatigued_core::install::{self, Files, UPDATE, UPDATE_LOG};
use unfatigued_core::release::{Latest, Version, LATEST, SETUP};

/// Another address can be built in, to test an update before it is public.
const RELEASES: &str = match option_env!("UNFATIGUED_RELEASES") {
    Some(address) => address,
    None => "https://github.com/adrianlungu/metal-unfatigued/releases",
};
/// More than any release will have.
const MOST_BYTES: usize = 32 << 20;

#[link(name = "wininet")]
extern "system" {
    fn InternetOpenW(
        agent: *const u16,
        access: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> usize;
    fn InternetOpenUrlW(
        internet: usize,
        url: *const u16,
        headers: *const u16,
        length: u32,
        flags: u32,
        context: usize,
    ) -> usize;
    fn HttpQueryInfoW(
        request: usize,
        what: u32,
        buffer: *mut c_void,
        length: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn InternetReadFile(request: usize, buffer: *mut u8, length: u32, read: *mut u32) -> i32;
    fn InternetCloseHandle(handle: usize) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, id: u32) -> usize;
    fn WaitForSingleObject(handle: usize, milliseconds: u32) -> u32;
}

struct Internet(usize);

impl Drop for Internet {
    fn drop(&mut self) {
        // SAFETY: the handle is ours, and closed once.
        unsafe { InternetCloseHandle(self.0) };
    }
}

fn opened(handle: usize) -> Result<Internet, String> {
    match handle {
        0 => Err(std::io::Error::last_os_error().to_string()),
        handle => Ok(Internet(handle)),
    }
}

fn fetch(address: &str) -> Result<Vec<u8>, String> {
    // Not from or into the cache, no cookies, no windows.
    const FLAGS: u32 = 0x8000_0000 | 0x0400_0000 | 0x0008_0000 | 0x0000_0200 | 0x0000_0100;
    const STATUS_AS_NUMBER: u32 = 19 | 0x2000_0000;
    let none = core::ptr::null();
    let agent = window::wide("Metal Unfatigued");
    let url = window::wide(address);
    // SAFETY: strings and buffers outlive the calls that use them, and lengths
    // are those of the buffers.
    unsafe {
        let internet = opened(InternetOpenW(agent.as_ptr(), 0, none, none, 0))?;
        let request = opened(InternetOpenUrlW(
            internet.0,
            url.as_ptr(),
            none,
            0,
            FLAGS,
            0,
        ))?;
        let (mut status, mut size) = (0u32, 4);
        let result = (&raw mut status).cast();
        HttpQueryInfoW(
            request.0,
            STATUS_AS_NUMBER,
            result,
            &mut size,
            core::ptr::null_mut(),
        );
        if status != 200 {
            return Err(format!("{address} answered {status}"));
        }
        let (mut all, mut part) = (Vec::new(), vec![0u8; 1 << 16]);
        loop {
            let mut read = 0;
            let length = part.len() as u32;
            if InternetReadFile(request.0, part.as_mut_ptr(), length, &mut read) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            if read == 0 {
                return Ok(all);
            }
            all.extend_from_slice(&part[..read as usize]);
            if all.len() > MOST_BYTES {
                return Err(format!("{address} is too large"));
            }
        }
    }
}

/// The Setup of a newer version, if there is one.
fn newer() -> Result<Option<(Version, Vec<u8>)>, String> {
    let latest = fetch(&format!("{RELEASES}/latest/download/{LATEST}"))?;
    let latest = Latest::parse(&String::from_utf8_lossy(&latest))
        .ok_or_else(|| format!("{LATEST} makes no sense"))?;
    if latest.version <= Version::own() {
        return Ok(None);
    }
    let setup = fetch(&format!("{RELEASES}/download/v{}/{SETUP}", latest.version))?;
    if !latest.is(&setup) {
        return Err(format!("the Setup of {} is damaged", latest.version));
    }
    Ok(Some((latest.version, setup)))
}

/// `/update PID`, from the game's folder.
pub fn start(game: u32) {
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const FOREVER: u32 = u32::MAX;
    let program = std::env::current_exe().unwrap_or_default();
    let Some(folder) = program.parent() else {
        return;
    };
    let log = |text: &str| {
        let _ = std::fs::write(folder.join(UPDATE_LOG), format!("{text}\r\n"));
    };
    // SAFETY: takes no pointers. Opened now, so that the number cannot come to
    // mean another program.
    let game = unsafe { OpenProcess(SYNCHRONIZE, 0, game) };
    let waiting = folder.join(UPDATE);
    let _ = std::fs::remove_file(&waiting);
    let (version, setup) = match newer() {
        Ok(Some(newer)) => newer,
        Ok(None) => return log(&format!("{} is the latest version", Version::own())),
        Err(problem) => return log(&format!("could not look for an update: {problem}")),
    };
    if let Err(problem) = std::fs::write(&waiting, setup) {
        return log(&format!("could not save the update: {problem}"));
    }
    log(&format!("{version} is installed when the game ends"));
    if game != 0 {
        // SAFETY: the handle is open.
        unsafe { WaitForSingleObject(game, FOREVER) };
    }
    if let Err(problem) = Command::new(&waiting).arg("/finish").arg(folder).spawn() {
        log(&format!("could not start the update: {problem}"));
    }
}

/// `/finish FOLDER`, by the new Setup. The old one may still be ending.
pub fn finish(folder: &Path, files: &Files) {
    let mut result = Ok(());
    for _ in 0..20 {
        result = install::install(folder, files, &install::settings(folder));
        if result.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let text = match result {
        Ok(()) => format!("updated to {}\r\n", Version::own()),
        Err(problem) => format!("could not update to {}: {problem}\r\n", Version::own()),
    };
    let _ = std::fs::write(folder.join(UPDATE_LOG), text);
}
