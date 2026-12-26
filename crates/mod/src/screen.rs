//! Any screen size, with menus in their right shape.
//!
//! The renderer picks its screen size from a table of six. The entry in use is
//! replaced before it is read, by a size in the shape of the window. GlideVK
//! then draws that over the whole window, at the window's resolution.
//!
//! Menus are laid out on 640x480 and stretched by two factors at drawing time,
//! while clicks are compared before stretching. So only drawing changes here:
//! both factors become the same, and an offset centres the result.
use crate::game::{self, Game};
use crate::win32::*;
use crate::{glide, log};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use unfatigued_core::layout::{self, MenuPlace};

const SIZES: usize = 0x3_4224;
const ORIGINAL: [(u32, u32); 6] = [
    (640, 480),
    (800, 600),
    (960, 720),
    (1024, 768),
    (1280, 1024),
    (1600, 1200),
];
/// Asks GlideVK to take the size of the window.
const RESOLUTION_OF_WINDOW: i32 = 0xff;

/// `fadd [786432.0]` after a menu coordinate was stretched. 786432 makes the
/// graphics card round to sixteenths of a pixel; adding more moves the result.
const ADD_SNAP: [u8; 2] = [0xd8, 0x05];
const SNAP: f32 = 786_432.0;
const SNAP_RVA: u32 = 0x2_e2bc;
const ADDS_X: [usize; 4] = [0xaf40, 0xaf5c, 0x2_3d8d, 0x2_3dc3];
const ADDS_Y: [usize; 4] = [0xaf78, 0xaf90, 0x2_3df9, 0x2_3e2f];
/// `fmul [1/640]` and `fmul [1/480]`, which give the factors.
const MULTIPLY: [u8; 2] = [0xd8, 0x0d];
const FACTORS: [(usize, u32); 2] = [(0x8af0, 0x2_eac4), (0x8b05, 0x2_eac0)];

/// `CRendScaledScreenSprite`'s methods that draw a picture and that mark a
/// part of the screen as changed.
const DRAW_SLOT: usize = 0x2_fab4;
const DRAW: usize = 0x2_39e0;
const CHANGED_SLOT: usize = 0x2_fab8;
const CHANGED: usize = 0x2_3e90;
const ADD_CHANGED: usize = 0x2_44f0;
const CHANGED_LIST: usize = 0xc_b24c;

/// Values the patched instructions read, as `f32` bits.
static SNAP_X: AtomicU32 = AtomicU32::new(0);
static SNAP_Y: AtomicU32 = AtomicU32::new(0);
static FACTOR_X: AtomicU32 = AtomicU32::new(0);
static FACTOR_Y: AtomicU32 = AtomicU32::new(0);

struct Screen {
    size: (u32, u32),
    place: MenuPlace,
    clip: [u32; 4],
    /// How much of the 640x480 the menus have drawn on in this frame.
    drawn: u64,
    /// Frames left in which a white border is shown.
    flash: u32,
}

static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);

/// Patch the renderer, unless this copy of it already is.
unsafe fn patch_menus(game: Game) -> bool {
    let base = game.renderer;
    let mut sites = Vec::new();
    let mut add = |at: usize, opcode: [u8; 2], constant: u32, value: &'static AtomicU32| {
        sites.push((at, opcode, base as u32 + constant, value.as_ptr() as u32));
    };
    for at in ADDS_X {
        add(at, ADD_SNAP, SNAP_RVA, &SNAP_X);
    }
    for at in ADDS_Y {
        add(at, ADD_SNAP, SNAP_RVA, &SNAP_Y);
    }
    for ((at, constant), value) in FACTORS.into_iter().zip([&FACTOR_X, &FACTOR_Y]) {
        add(at, MULTIPLY, constant, value);
    }
    let slots = [
        (DRAW_SLOT, base + DRAW, draw as *const () as usize),
        (CHANGED_SLOT, base + CHANGED, changed as *const () as usize),
    ];
    let expected = sites.iter().all(|&(at, opcode, original, ours)| {
        let operand = game::read::<u32>(base + at + 2);
        game::read::<[u8; 2]>(base + at) == opcode && (operand == original || operand == ours)
    }) && slots.iter().all(|&(at, original, ours)| {
        let method = game::read::<usize>(base + at);
        method == original || method == ours
    });
    expected
        && sites
            .iter()
            .all(|&(at, _, _, ours)| game::patch(base + at + 2, ours))
        && slots
            .iter()
            .all(|&(at, _, ours)| game::patch(base + at, ours))
}

/// The picture's position in a `CRendScreenSprite`.
#[repr(C)]
struct Sprite {
    before: [u32; 5],
    bounds: [i32; 4],
}

unsafe extern "thiscall" fn draw(
    sprite: *const Sprite,
    x: i32,
    y: i32,
    clip: *const [i32; 4],
    colour: u32,
    last: u32,
) -> usize {
    let (bounds, limit) = ((*sprite).bounds, *clip);
    let width = (bounds[2] + x).min(limit[2]).min(640) - (bounds[0] + x).max(limit[0]).max(0);
    let height = (bounds[3] + y).min(limit[3]).min(480) - (bounds[1] + y).max(limit[1]).max(0);
    if let Ok(mut screen) = SCREEN.lock() {
        if let Some(screen) = screen.as_mut() {
            screen.drawn += width.max(0) as u64 * height.max(0) as u64;
        }
    }
    let Some(game) = game::find() else { return 0 };
    let original: unsafe extern "thiscall" fn(
        *const Sprite,
        i32,
        i32,
        *const [i32; 4],
        u32,
        u32,
    ) -> usize = core::mem::transmute(game.renderer + DRAW);
    original(sprite, x, y, clip, colour, last)
}

unsafe extern "thiscall" fn changed(_sprite: *const Sprite, rect: *const [i32; 4]) {
    let place = match SCREEN.lock() {
        Ok(screen) => screen.as_ref().map(|screen| screen.place),
        Err(_) => None,
    };
    let (Some(place), Some(game)) = (place, game::find()) else {
        return;
    };
    let x = |value: i32| (value as f32 * place.scale.0 + place.offset.0) as i32;
    let y = |value: i32| (value as f32 * place.scale.1 + place.offset.1) as i32;
    let [x0, y0, x1, y1] = *rect;
    let add: unsafe extern "thiscall" fn(usize, i32, i32, i32, i32) =
        core::mem::transmute(game.renderer + ADD_CHANGED);
    let list = game::read::<usize>(game.renderer + CHANGED_LIST);
    add(list, y(y0), y(y1) + 1, x(x0), x(x1) + 1);
}

pub fn remember_clip(clip: [u32; 4]) {
    if let Ok(mut screen) = SCREEN.lock() {
        if let Some(screen) = screen.as_mut() {
            screen.clip = clip;
        }
    }
}

/// Where the menus are on the screen.
pub unsafe fn menu_place(game: Game) -> MenuPlace {
    let ours = SCREEN.lock().ok().and_then(|s| s.as_ref().map(|s| s.place));
    ours.unwrap_or_else(|| MenuPlace::stretched(size(game)))
}

/// The size the game draws at.
pub unsafe fn size(game: Game) -> (u32, u32) {
    let ours = SCREEN.lock().ok().and_then(|s| s.as_ref().map(|s| s.size));
    ours.unwrap_or_else(|| {
        let resolution = game::read::<usize>(game.exe + game::RESOLUTION);
        ORIGINAL[resolution.min(ORIGINAL.len() - 1)]
    })
}

/// Show a white border for a moment, as an answer to a key.
pub fn flash() {
    if let Ok(mut screen) = SCREEN.lock() {
        if let Some(screen) = screen.as_mut() {
            screen.flash = 20;
        }
    }
}

/// Blacken what a full-screen menu leaves free. The game only repaints its
/// 640x480, so the last battle would stay visible beside it.
pub fn before_swap() {
    let Ok(mut screen) = SCREEN.lock() else {
        return;
    };
    let Some(screen) = screen.as_mut() else {
        return;
    };
    let full = u64::from(layout::MENU.0 * layout::MENU.1);
    if screen.drawn >= full * 9 / 10 {
        for bar in screen.place.bars(screen.size).into_iter().flatten() {
            glide::clip(bar);
            glide::clear(0);
        }
        glide::clip(screen.clip);
    }
    screen.drawn = 0;
    if screen.flash > 0 {
        screen.flash -= 1;
        const THICK: u32 = 6;
        let (w, h) = screen.size;
        for side in [
            [0, 0, w, THICK],
            [0, h - THICK, w, h],
            [0, 0, THICK, h],
            [w - THICK, 0, w, h],
        ] {
            glide::clip(side);
            glide::clear(0x00ff_ffff);
        }
        glide::clip(screen.clip);
    }
}

const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
const SWP_NOMOVE: u32 = 2;
const SWP_NOZORDER: u32 = 4;
const SWP_NOACTIVATE: u32 = 0x10;
const SWP_FRAMECHANGED: u32 = 0x20;
const SWP_SHOWWINDOW: u32 = 0x40;
/// Title bar, border, and buttons to close and minimise, as GlideVK's windows.
const WS_FRAMED: u32 = 0x00ca_0000;
const WS_POPUP_VISIBLE: u32 = 0x9000_0000;

/// Bounds of the monitor the window is on: all of it, and without the menu bar
/// and Dock or the taskbar.
unsafe fn monitor(hwnd: isize) -> Option<(Rect, Rect)> {
    if cfg!(feature = "large-monitor") {
        let all = [0, 0, 2560, 1440];
        return Some((all, all));
    }
    let mut info = MonitorInfo {
        size: core::mem::size_of::<MonitorInfo>() as u32,
        monitor: [0; 4],
        work: [0; 4],
        flags: 0,
    };
    let monitor = MonitorFromWindow(hwnd, 2);
    (monitor != 0 && GetMonitorInfoA(monitor, &mut info) != 0).then_some((info.monitor, info.work))
}

fn extent(rect: Rect) -> (u32, u32) {
    (
        (rect[2] - rect[0]).max(1) as u32,
        (rect[3] - rect[1]).max(1) as u32,
    )
}

/// Resize the window so that its picture has `size`, centred on `on` if given.
unsafe fn set_picture(hwnd: isize, size: (u32, u32), on: Option<Rect>) {
    let mut outer = [0, 0, size.0 as i32, size.1 as i32];
    let style = GetWindowLongA(hwnd, GWL_STYLE) as u32;
    let ex_style = GetWindowLongA(hwnd, GWL_EXSTYLE) as u32;
    AdjustWindowRectEx(&mut outer, style, 0, ex_style);
    let (w, h) = (outer[2] - outer[0], outer[3] - outer[1]);
    let (x, y, flags) = match on {
        Some(on) => (
            on[0] + ((on[2] - on[0] - w) / 2).max(0),
            on[1] + ((on[3] - on[1] - h) / 2).max(0),
            SWP_NOZORDER | SWP_NOACTIVATE,
        ),
        None => (0, 0, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE),
    };
    SetWindowPos(hwnd, 0, x, y, w, h, flags);
}

/// Open GlideVK on the game's window with a size of our choice.
pub unsafe fn open(game: Game, rest: [i32; 5]) -> i32 {
    let settings = glide::settings();
    let hwnd = game::read::<isize>(game.exe + game::WINDOW);
    let index = (game::read::<u32>(game.exe + game::RESOLUTION) as usize).min(5);
    let windowed = glide::windowed();
    let bounds = monitor(hwnd);
    let picture = match (windowed, bounds) {
        (false, Some((all, _))) => extent(all),
        (true, Some((_, work))) => {
            // Windows cuts off a window larger than its screen, which would
            // change its shape after the game got its size.
            let mut frame = [0; 4];
            AdjustWindowRectEx(&mut frame, WS_FRAMED, 0, 0);
            let (w, h) = extent(work);
            let room = (
                w.saturating_sub((frame[2] - frame[0]) as u32),
                h.saturating_sub((frame[3] - frame[1]) as u32),
            );
            let wanted = settings.window.unwrap_or_else(|| layout::window_size(room));
            layout::fit(wanted, room)
        }
        (_, None) => settings.window.unwrap_or(ORIGINAL[index]),
    };
    // 640x480 has its own toolbar without the lower panels: leave it as it is.
    let size = match index {
        0 => ORIGINAL[0],
        _ => layout::game_size(picture, settings.interface_height),
    };
    game::patch(game.renderer + SIZES + index * 8, size);

    let mut place = MenuPlace::centred(size);
    // Also seen during a battle, if there is a title bar.
    if let Ok(title) = std::ffi::CString::new(format!("Metal Fatigue - {}", log::version())) {
        SetWindowTextA(hwnd, title.as_ptr());
    }
    if !patch_menus(game) {
        log::write("menus: unexpected code in the renderer, left as they are");
        place = MenuPlace::stretched(size);
    }
    let set = |value: &AtomicU32, to: f32| value.store(to.to_bits(), Relaxed);
    set(&SNAP_X, SNAP + place.offset.0);
    set(&SNAP_Y, SNAP + place.offset.1);
    set(&FACTOR_X, place.scale.0 / size.0 as f32);
    set(&FACTOR_Y, place.scale.1 / size.1 as f32);
    if let Ok(mut screen) = SCREEN.lock() {
        *screen = Some(Screen {
            size,
            place,
            clip: [0, 0, size.0, size.1],
            drawn: 0,
            flash: 0,
        });
    }

    // GlideVK takes the window's size as the game's. Afterwards the window can
    // be any size: GlideVK follows it and scales what the game draws.
    set_picture(hwnd, size, None);
    let opened = glide::win_open(hwnd as usize, RESOLUTION_OF_WINDOW, rest);
    match bounds {
        Some((_, work)) if windowed => set_picture(hwnd, picture, Some(work)),
        Some((all, _)) => {
            SetWindowLongA(hwnd, GWL_STYLE, WS_POPUP_VISIBLE as i32);
            SetWindowPos(
                hwnd,
                0,
                all[0],
                all[1],
                all[2] - all[0],
                all[3] - all[1],
                SWP_FRAMECHANGED | SWP_SHOWWINDOW,
            );
        }
        None => {}
    }
    let mut client = [0; 4];
    GetClientRect(hwnd, &mut client);
    log::write(&format!(
        "screen: game {}x{} (option {index}), drawn at {}x{}, {}, menus {place:?}, opened={opened}",
        size.0,
        size.1,
        client[2],
        client[3],
        if windowed { "window" } else { "full screen" },
    ));
    opened
}
