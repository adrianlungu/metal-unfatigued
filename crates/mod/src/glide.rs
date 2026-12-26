//! The Glide functions: GlideVK's, with a few replaced.
use crate::win32::*;
use crate::{
    background, camera, crash, game, ground, log, mouse, network, particles, report, screen, text,
    units, update, watchdog,
};
use core::ffi::CStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use unfatigued_core::settings::{self, Mode, Settings};

include!(concat!(env!("OUT_DIR"), "/names.rs"));
core::arch::global_asm!(include_str!(concat!(env!("OUT_DIR"), "/forward.s")));

/// GlideVK's functions, in the order of [`NAMES`]. Zero until first used.
#[no_mangle]
static MU_TARGETS: [AtomicUsize; NAMES.len()] = [const { AtomicUsize::new(0) }; NAMES.len()];

pub fn settings() -> &'static Settings {
    static SETTINGS: OnceLock<Settings> = OnceLock::new();
    SETTINGS.get_or_init(|| {
        let text = std::fs::read(settings::FILE_NAME).unwrap_or_default();
        Settings::parse(&String::from_utf8_lossy(&text))
    })
}

/// Whether to show the game in a window.
pub fn windowed() -> bool {
    static WINDOWED: OnceLock<bool> = OnceLock::new();
    *WINDOWED.get_or_init(|| match settings().mode {
        Mode::Window => true,
        Mode::FullScreen => false,
        Mode::Auto => std::env::var("GLIDEVK_WINDOWED").is_ok_and(|v| !v.is_empty() && v != "0"),
    })
}

/// Load GlideVK. Not in `DllMain`, where loading libraries is not allowed.
#[no_mangle]
extern "C" fn mu_resolve() {
    if game::look().is_some() && settings().widescreen {
        // The mod places the window itself. This keeps GlideVK from changing
        // the display mode. It has to be known before that is overwritten
        // whether the player wants a window.
        windowed();
        std::env::set_var("GLIDEVK_WINDOWED", "1");
    }
    if !settings().smooth_picture {
        std::env::set_var("GLIDEVK_SMOOTH", "0");
    }
    // SAFETY: plain loader calls. The table is only ever filled with addresses
    // of functions that take the same arguments as the ones exported here.
    unsafe {
        let module = LoadLibraryA(c"glidevk.dll".as_ptr());
        if module == 0 {
            MessageBoxA(
                0,
                c"glidevk.dll is missing. Run Metal Unfatigued Setup again.".as_ptr(),
                c"Metal Unfatigued".as_ptr(),
                0x10,
            );
            ExitProcess(1);
        }
        for (target, name) in MU_TARGETS.iter().zip(NAMES) {
            let address = match GetProcAddress(module, name.as_ptr()) {
                0 => unsupported as *const () as usize,
                address => address,
            };
            target.store(address, Ordering::Release);
        }
    }
}

/// Stands in for a function that this GlideVK does not have.
extern "C" fn unsupported() -> ! {
    log::write("this glidevk.dll lacks a function the game uses");
    // SAFETY: takes no pointers.
    unsafe { ExitProcess(1) }
}

fn target(name: &CStr) -> usize {
    let index = NAMES.iter().position(|n| *n == name).unwrap_or(0);
    if MU_TARGETS[index].load(Ordering::Acquire) == 0 {
        mu_resolve();
    }
    MU_TARGETS[index].load(Ordering::Acquire)
}

/// A function only GlideVK has, by its two possible names, or 0 if it is too old.
pub fn own_function(decorated: &CStr, plain: &CStr) -> usize {
    // SAFETY: a plain loader call.
    unsafe {
        game::address_of(c"glidevk.dll", decorated).max(game::address_of(c"glidevk.dll", plain))
    }
}

/// GlideVK's `glidevkText`, or 0 if it is too old to have it.
fn text_function() -> usize {
    static AT: OnceLock<usize> = OnceLock::new();
    *AT.get_or_init(|| own_function(c"_glidevkText@4", c"glidevkText"))
}

pub fn has_text() -> bool {
    text_function() != 0
}

/// Tell GlideVK whether the textures the game loads now are text.
pub fn text(on: bool) {
    let at = text_function();
    if at != 0 {
        // SAFETY: GlideVK's function of that name has this signature.
        let function: unsafe extern "system" fn(i32) = unsafe { core::mem::transmute(at) };
        // SAFETY: it only sets a flag.
        unsafe { function(i32::from(on)) };
    }
}

macro_rules! glidevk {
    ($name:literal ($($arg:expr => $ty:ty),*) $(-> $ret:ty)?) => {{
        static AT: OnceLock<usize> = OnceLock::new();
        let at = *AT.get_or_init(|| target($name));
        // SAFETY: GlideVK's function of that name has this signature.
        let function: unsafe extern "system" fn($($ty),*) $(-> $ret)? =
            unsafe { core::mem::transmute(at) };
        #[allow(unused_unsafe)]
        unsafe { function($($arg),*) }
    }};
}

pub fn win_open(hwnd: usize, resolution: i32, rest: [i32; 5]) -> i32 {
    let [refresh, format, origin, colour, auxiliary] = rest;
    glidevk!(c"_grSstWinOpen@28"(hwnd => usize, resolution => i32, refresh => i32,
        format => i32, origin => i32, colour => i32, auxiliary => i32) -> i32)
}

pub fn clip(rect: [u32; 4]) {
    let [x0, y0, x1, y1] = rect;
    glidevk!(c"_grClipWindow@16"(x0 => u32, y0 => u32, x1 => u32, y1 => u32))
}

pub fn clear(colour: u32) {
    glidevk!(c"_grBufferClear@12"(colour => u32, 0 => u32, 0 => u32))
}

/// The picture on screen, in RGB565 from the top.
pub fn picture(width: u32, height: u32) -> Vec<u16> {
    const FRONT_BUFFER: u32 = 0;
    let mut pixels = vec![0u16; (width * height) as usize];
    glidevk!(c"_grLfbReadRegion@28"(FRONT_BUFFER => u32, 0 => u32, 0 => u32, width => u32,
        height => u32, width * 2 => u32, pixels.as_mut_ptr() => *mut u16) -> i32);
    pixels
}

#[no_mangle]
extern "system" fn mu_win_open(
    hwnd: usize,
    resolution: i32,
    refresh: i32,
    format: i32,
    origin: i32,
    colour: i32,
    auxiliary: i32,
) -> i32 {
    let rest = [refresh, format, origin, colour, auxiliary];
    game::stay_loaded();
    if settings().auto_update {
        update::look();
    }
    let Some(game) = game::look() else {
        log::write("not the known build of the game: nothing is changed");
        return win_open(hwnd, resolution, rest);
    };
    // SAFETY: `game` is the build these were written for. The game opens Glide
    // on its main thread, before that uses any of what they change.
    unsafe {
        if settings().crash_report {
            crash::install();
        }
        if settings().network_fix {
            network::install();
            network::quicken(game);
        }
        particles::guard(game);
        if settings().sharp_text {
            text::install(game);
        }
        ground::install(game);
        let opened = if settings().widescreen {
            screen::open(game, rest)
        } else {
            win_open(hwnd, resolution, rest)
        };
        camera::install(game);
        mouse::install(game);
        background::install(game);
        watchdog::install();
        opened
    }
}

#[no_mangle]
extern "system" fn mu_buffer_swap(interval: i32) {
    screen::before_swap();
    glidevk!(c"_grBufferSwap@4"(interval => i32));
    if let Some(game) = game::find() {
        // SAFETY: `game` is the build the offsets are for, and this is the
        // game's main thread, between frames.
        unsafe { units::frame(game) };
    }
    ground::frame();
    watchdog::frame();
    report::frame();
}

#[no_mangle]
extern "system" fn mu_clip_window(x0: u32, y0: u32, x1: u32, y1: u32) {
    screen::remember_clip([x0, y0, x1, y1]);
    clip([x0, y0, x1, y1])
}
