//! Where things are in the game's memory.
//!
//! Addresses are offsets into `MFatigue.exe` and `GlideRendEng.dll` of the
//! builds in `unfatigued_core::pe`. Both are found at their base address at run
//! time, so it does not matter where they are loaded.
use crate::win32::*;
use core::ffi::CStr;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use unfatigued_core::pe::{self, Build};

#[derive(Clone, Copy)]
pub struct Game {
    pub exe: usize,
    pub renderer: usize,
}

/// `?Resolution@@3HA`: 0 for 640x480 up to 5 for 1600x1200.
pub const RESOLUTION: usize = 0x12_2d5c;
/// The game's window.
pub const WINDOW: usize = 0x12_29e4;
/// `?pInputDevice@@3PAVCInputDevice@@A` as the game's own code reads it.
pub const INPUT: usize = 0x12_0b24;
pub const INPUT_MOUSE: usize = 8;
/// `?pCamera@@3PAVCCamera@@A`.
pub const CAMERA: usize = 0x17_a070;
/// The pointer and selection of a running battle, or null.
pub const BATTLE_UI: usize = 0x12_29f8;
/// How close to the edge the pointer scrolls, in pixels.
pub const EDGE_MARGIN: usize = 0x11_240c;
/// `?Screen2World@CCamera@@QAEABVCVector@@ABV2@AAV2@@Z`.
pub const SCREEN_TO_WORLD: usize = 0x5_e590;
/// Seconds of play, as a float.
pub const TIME: usize = 0x17_a028;

unsafe fn image(base: usize) -> &'static [u8] {
    let header = core::slice::from_raw_parts(base as *const u8, 0x1000);
    let size = pe::build_of(header).map_or(0x1000, |build| build.image_size as usize);
    core::slice::from_raw_parts(base as *const u8, size)
}

unsafe fn is_build(base: usize, build: Build) -> bool {
    let header = core::slice::from_raw_parts(base as *const u8, 0x1000);
    pe::build_of(header) == Some(build)
}

static EXE: AtomicUsize = AtomicUsize::new(0);
static RENDERER: AtomicUsize = AtomicUsize::new(0);

/// Look for the game again. When its options change, it unloads the renderer
/// and loads it anew, often elsewhere, and opens Glide again after that.
pub fn look() -> Option<Game> {
    // SAFETY: the loader returns the bases, and headers are always mapped.
    unsafe {
        let exe = GetModuleHandleA(core::ptr::null());
        let renderer = GetModuleHandleA(c"GlideRendEng.dll".as_ptr());
        let known = renderer != 0 && is_build(exe, pe::GAME) && is_build(renderer, pe::RENDERER);
        EXE.store(if known { exe } else { 0 }, Relaxed);
        RENDERER.store(if known { renderer } else { 0 }, Relaxed);
    }
    find()
}

/// The running game, if it is the build the mod knows.
pub fn find() -> Option<Game> {
    let (exe, renderer) = (EXE.load(Relaxed), RENDERER.load(Relaxed));
    (exe != 0).then_some(Game { exe, renderer })
}

/// Keep this library loaded until the game ends. It would otherwise be unloaded
/// together with the renderer, while the mouse, DirectPlay and the crash report
/// still call into it.
pub fn stay_loaded() {
    const PIN: u32 = 1;
    const FROM_ADDRESS: u32 = 4;
    let mut module = 0;
    // SAFETY: any address in this library identifies it.
    unsafe { GetModuleHandleExA(PIN | FROM_ADDRESS, stay_loaded as *const _, &mut module) };
}

pub unsafe fn read<T: Copy>(at: usize) -> T {
    core::ptr::read_unaligned(at as *const T)
}

/// Write to memory that may be read-only, such as code.
pub unsafe fn patch<T: Copy>(at: usize, value: T) -> bool {
    const PAGE_EXECUTE_READWRITE: u32 = 0x40;
    let size = core::mem::size_of::<T>();
    let mut old = 0;
    if VirtualProtect(at as *mut _, size, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
        return false;
    }
    core::ptr::write_unaligned(at as *mut T, value);
    VirtualProtect(at as *mut _, size, old, &mut old);
    true
}

/// Point every import of `target` in the module at `base` to `value`.
pub unsafe fn replace_import(base: usize, target: usize, value: usize) -> usize {
    pe::import_slots(image(base), target as u32)
        .into_iter()
        .filter(|slot| patch(base + slot, value))
        .count()
}

pub unsafe fn address_of(module: &CStr, name: &CStr) -> usize {
    match GetModuleHandleA(module.as_ptr()) {
        0 => 0,
        module => GetProcAddress(module, name.as_ptr()),
    }
}
