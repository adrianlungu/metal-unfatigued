//! Reading the mouse.
//!
//! The game reads it through DirectInput. The device's method table is replaced
//! by a copy, so that the mod sees what the game reads.
//!
//! The game wants the mouse for itself alone. In a window that would keep the
//! pointer inside the picture, and Wine's Mac driver keeps the window in place
//! meanwhile. So there the mouse stays everyone's, and the game's arrow is put
//! where the player's own pointer is.
use crate::game::{self, Game};
use crate::win32::*;
use crate::{background, camera, glide, log, screen};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use unfatigued_core::pointer::{Clicks, Place, Pointer};

/// `IDirectInputDeviceA` has 18 methods. Wine uses one table of 32 for every
/// version of the interface; the game never calls past the first 18.
const METHODS: usize = 18;
const UNACQUIRE: usize = 8;
const GET_DEVICE_STATE: usize = 9;
const SET_COOPERATIVE_LEVEL: usize = 13;
/// `DISCL_NONEXCLUSIVE | DISCL_FOREGROUND`.
const SHARED: u32 = 2 | 4;

static TABLE: [AtomicUsize; METHODS] = [const { AtomicUsize::new(0) }; METHODS];
static GET_STATE: AtomicUsize = AtomicUsize::new(0);
static SET_LEVEL: AtomicUsize = AtomicUsize::new(0);

/// `DIMOUSESTATE`.
#[repr(C)]
struct MouseState {
    x: i32,
    y: i32,
    wheel: i32,
    buttons: [u8; 4],
}

/// The menus' arrow, on their 640x480: `x` and `y` in the object at `MENUS`.
const MENUS: usize = 0x12_2a00;
const MENU_ARROW: usize = 0x84;

struct Last {
    buttons: [u8; 4],
    clicks: Clicks,
    pointer: Option<Pointer>,
}

static LAST: Mutex<Last> = Mutex::new(Last {
    buttons: [0; 4],
    clicks: Clicks::new(),
    pointer: None,
});

unsafe fn locate(game: Game) -> Option<Pointer> {
    let hwnd = game::read::<isize>(game.exe + game::WINDOW);
    let (mut point, mut origin) = ([0; 2], [0; 2]);
    let (mut client, mut window) = ([0; 4], [0; 4]);
    let known = GetCursorPos(&mut point) != 0
        && GetClientRect(hwnd, &mut client) != 0
        && GetWindowRect(hwnd, &mut window) != 0
        && ClientToScreen(hwnd, &mut origin) != 0;
    known.then(|| {
        let from_corner = [point[0] - origin[0], point[1] - origin[1]];
        let title = origin[1] - window[1];
        Pointer::new(
            from_corner,
            [client[2], client[3]],
            title,
            screen::size(game),
        )
    })
}

/// Put the arrows of the battle and of the menus where the pointer is. The game
/// keeps both on its screen.
unsafe fn place_arrows(game: Game, at: [f32; 2]) {
    if let Some(arrow) = camera::arrow(game) {
        core::ptr::write_unaligned(arrow as *mut [f32; 2], at);
    }
    let menus = game::read::<usize>(game.exe + MENUS);
    if menus != 0 {
        let place = screen::menu_place(game);
        let on_menu = [
            (at[0] - place.offset.0) / place.scale.0,
            (at[1] - place.offset.1) / place.scale.1,
        ];
        core::ptr::write_unaligned((menus + MENU_ARROW) as *mut [f32; 2], on_menu);
    }
}

/// The game draws an arrow of its own over the picture.
unsafe fn show_system_pointer(on: bool) {
    const IDC_ARROW: usize = 32512;
    SetCursor(if on { LoadCursorA(0, IDC_ARROW) } else { 0 });
}

unsafe fn read_in_window(game: Game, state: Option<&mut MouseState>) {
    let Ok(mut last) = LAST.lock() else { return };
    let last = &mut *last;
    let (Some(state), Some(pointer)) = (state, locate(game)) else {
        // Another program has the focus.
        if last.pointer.take().is_some() {
            show_system_pointer(true);
        }
        last.buttons = [0; 4];
        camera::release(game);
        return;
    };
    let before = last.pointer.replace(pointer);
    let on_picture = pointer.place == Place::Picture;
    if on_picture {
        show_system_pointer(false);
    } else {
        state.wheel = 0;
        if before.is_none_or(|before| before.place == Place::Picture) {
            show_system_pointer(true);
        }
    }
    let buttons = state.buttons;
    state.buttons = last.clicks.filter(last.buttons, buttons, pointer.place);
    last.buttons = buttons;
    (state.x, state.y) = (0, 0);
    let from = before.unwrap_or(pointer).at;
    let by = [pointer.at[0] - from[0], pointer.at[1] - from[1]];
    // The map moves by where the arrow was, then the arrow follows.
    let held = state.buttons[2] & 0x80 != 0;
    camera::drag(game, held, from, by);
    camera::scroll_at_edges(game, pointer.place != Place::Away);
    place_arrows(game, pointer.at);
}

unsafe extern "system" fn get_device_state(
    device: *mut usize,
    size: u32,
    state: *mut MouseState,
) -> i32 {
    let original: unsafe extern "system" fn(*mut usize, u32, *mut MouseState) -> i32 =
        core::mem::transmute(GET_STATE.load(Relaxed));
    let result = original(device, size, state);
    let Some(game) = game::find() else {
        return result;
    };
    if glide::windowed() && !background::in_front(game) {
        read_in_window(game, None);
        // Nothing moved, nothing pressed.
        core::ptr::write_bytes(state.cast::<u8>(), 0, size as usize);
        return 0;
    }
    let read = result == 0 && size as usize == core::mem::size_of::<MouseState>();
    let state = if read { state.as_mut() } else { None };
    if glide::windowed() {
        read_in_window(game, state);
        return result;
    }
    let held = state.as_ref().is_some_and(|s| s.buttons[2] & 0x80 != 0);
    let by = state
        .as_ref()
        .map_or([0.0; 2], |s| [s.x as f32, s.y as f32]);
    let arrow = camera::arrow(game).map_or([0.0; 2], |at| game::read(at));
    let dragging = camera::drag(game, held, arrow, by);
    camera::scroll_at_edges(game, true);
    if let (true, Some(state)) = (dragging, state) {
        (state.x, state.y) = (0, 0);
    }
    result
}

unsafe extern "system" fn set_cooperative_level(device: *mut usize, hwnd: isize, _: u32) -> i32 {
    let original: unsafe extern "system" fn(*mut usize, isize, u32) -> i32 =
        core::mem::transmute(SET_LEVEL.load(Relaxed));
    original(device, hwnd, SHARED)
}

/// Replace the mouse's method table once the game has a mouse. GlideVK may
/// have done the same before; its methods are then the ones called from here.
pub unsafe fn install(game: Game) {
    let windowed = glide::windowed();
    if !windowed && !glide::settings().middle_drag {
        return;
    }
    let input = game::read::<usize>(game.exe + game::INPUT);
    let mouse = match input {
        0 => 0,
        input => game::read::<usize>(input + game::INPUT_MOUSE),
    };
    if mouse == 0 {
        log::write("mouse: not found");
        return;
    }
    let methods = game::read::<usize>(mouse);
    if methods == TABLE.as_ptr() as usize {
        return;
    }
    for (index, slot) in TABLE.iter().enumerate() {
        slot.store(game::read(methods + index * 4), Relaxed);
    }
    GET_STATE.store(TABLE[GET_DEVICE_STATE].load(Relaxed), Relaxed);
    TABLE[GET_DEVICE_STATE].store(get_device_state as *const () as usize, Relaxed);
    let device = mouse as *mut usize;
    if windowed {
        const GCL_HCURSOR: i32 = -12;
        let hwnd = game::read::<isize>(game.exe + game::WINDOW);
        SetClassLongA(hwnd, GCL_HCURSOR, 0);
        SET_LEVEL.store(TABLE[SET_COOPERATIVE_LEVEL].load(Relaxed), Relaxed);
        TABLE[SET_COOPERATIVE_LEVEL].store(set_cooperative_level as *const () as usize, Relaxed);
        // The level can't change while the game has the mouse. It takes it
        // again in its next frame.
        let unacquire: unsafe extern "system" fn(*mut usize) -> i32 =
            core::mem::transmute(TABLE[UNACQUIRE].load(Relaxed));
        unacquire(device);
        let shared = set_cooperative_level(device, hwnd, SHARED) == 0;
        log::write(if shared {
            "mouse: shared, the window can be moved"
        } else {
            "mouse: could not be shared"
        });
    }
    core::ptr::write_unaligned(device, TABLE.as_ptr() as usize);
    if glide::settings().middle_drag {
        log::write("camera: the middle mouse button moves the map");
    }
}
