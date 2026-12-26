//! Playing on while another program is in front.
//!
//! Told that it is in the background, the game skips every frame, networking
//! included, and everyone in a multiplayer game waits for it. In a window it is
//! not told. Its keyboard and mouse only work in front, so it has to find
//! nothing pressed meanwhile: it would keep what it last saw.
use crate::game::{self, Game};
use crate::win32::*;
use crate::{glide, log};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const WM_ACTIVATEAPP: u32 = 0x1c;
const GWL_WNDPROC: i32 = -4;
/// The DirectInput keyboard in the game's input object.
const INPUT_KEYBOARD: usize = 0xc;
const METHODS: usize = 18;
const GET_DEVICE_STATE: usize = 9;

static WINDOW_PROCEDURE: AtomicUsize = AtomicUsize::new(0);
static KEYBOARD: [AtomicUsize; METHODS] = [const { AtomicUsize::new(0) }; METHODS];
static GET_KEYS: AtomicUsize = AtomicUsize::new(0);

pub unsafe fn in_front(game: Game) -> bool {
    GetForegroundWindow() == game::read::<isize>(game.exe + game::WINDOW)
}

unsafe extern "system" fn window_procedure(
    hwnd: isize,
    message: u32,
    wide: usize,
    long: isize,
) -> isize {
    if message == WM_ACTIVATEAPP && wide == 0 {
        return DefWindowProcA(hwnd, message, wide, long);
    }
    CallWindowProcA(WINDOW_PROCEDURE.load(Relaxed), hwnd, message, wide, long)
}

unsafe extern "system" fn get_keys(device: *mut usize, size: u32, keys: *mut u8) -> i32 {
    if game::find().is_some_and(|game| !in_front(game)) {
        core::ptr::write_bytes(keys, 0, size as usize);
        return 0;
    }
    let original: unsafe extern "system" fn(*mut usize, u32, *mut u8) -> i32 =
        core::mem::transmute(GET_KEYS.load(Relaxed));
    original(device, size, keys)
}

unsafe fn release_keys(game: Game) -> bool {
    let input = game::read::<usize>(game.exe + game::INPUT);
    let keyboard = match input {
        0 => 0,
        input => game::read::<usize>(input + INPUT_KEYBOARD),
    };
    if keyboard == 0 {
        return false;
    }
    let methods = game::read::<usize>(keyboard);
    if methods != KEYBOARD.as_ptr() as usize {
        for (index, slot) in KEYBOARD.iter().enumerate() {
            slot.store(game::read(methods + index * 4), Relaxed);
        }
        GET_KEYS.store(KEYBOARD[GET_DEVICE_STATE].load(Relaxed), Relaxed);
        KEYBOARD[GET_DEVICE_STATE].store(get_keys as *const () as usize, Relaxed);
        core::ptr::write_unaligned(keyboard as *mut usize, KEYBOARD.as_ptr() as usize);
    }
    true
}

pub unsafe fn install(game: Game) {
    if !glide::windowed() {
        return;
    }
    let hwnd = game::read::<isize>(game.exe + game::WINDOW);
    let ours = window_procedure as *const () as usize;
    if GetWindowLongA(hwnd, GWL_WNDPROC) as usize == ours {
        return;
    }
    // Without the keyboard part, a key held while leaving would stay down.
    if !release_keys(game) {
        log::write("background: no keyboard found, the game waits there");
        return;
    }
    let before = GetWindowLongA(hwnd, GWL_WNDPROC) as usize;
    WINDOW_PROCEDURE.store(before, Relaxed);
    SetWindowLongA(hwnd, GWL_WNDPROC, ours as i32);
    log::write("background: the game goes on there");
}
