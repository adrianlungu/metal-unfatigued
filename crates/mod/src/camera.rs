//! Moving the map with the middle mouse button held, at the edges, and zooming.
use crate::game::{self, Game};
use crate::{glide, log};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use unfatigued_core::layout::ground_at;

static DRAGGING: AtomicBool = AtomicBool::new(false);
static HELD: AtomicBool = AtomicBool::new(false);

/// Offsets in `CCamera`. Scrolling moves the aim, which the game keeps inside
/// the map each frame, and lets the position catch up with it.
const POSITION: usize = 0x78;
const AIM: usize = 0x94;
const FLYING: usize = 0xac;
const FOLLOWED_UNIT: usize = 0x114;
/// Offsets in the battle's interface.
const POINTER: usize = 0xf0;
const POINTER_GROUND_HEIGHT: usize = 0x104;
const HIDDEN_BY_MENU: usize = 0xf28;
/// The renderer's screen regions; the battlefield is the third.
const BATTLEFIELD: usize = 0xa_7328 + 2 * 16;

/// The farthest zoom: a constant the game compares with, and the value it then
/// sets with `mov [esi+0x90], imm32`.
const FARTHEST: f32 = -600.0;
const FARTHEST_COMPARED: usize = 0xd_a0c4;
const FARTHEST_SET: (usize, [u8; 6]) = (0x5_d13d, [0xc7, 0x86, 0x90, 0, 0, 0]);

const NO_EDGE: i32 = -1_000_000;
const EDGE: i32 = 8;

struct Battle {
    camera: usize,
    interface: usize,
}

/// The battle in front of the player, unless a menu covers it or the camera is
/// flying somewhere by itself.
unsafe fn battle(game: Game) -> Option<Battle> {
    let interface = game::read::<usize>(game.exe + game::BATTLE_UI);
    let camera = game::read::<usize>(game.exe + game::CAMERA);
    (interface != 0
        && camera != 0
        && game::read::<u32>(interface + HIDDEN_BY_MENU) == 0
        && game::read::<u32>(camera + FLYING) == 0)
        .then_some(Battle { camera, interface })
}

unsafe fn on_battlefield(game: Game, battle: &Battle) -> bool {
    let [x, y] = game::read::<[f32; 2]>(battle.interface + POINTER);
    let [x0, y0, x1, y1] = game::read::<[i32; 4]>(game.renderer + BATTLEFIELD);
    (x0 as f32..x1 as f32).contains(&x) && (y0 as f32..y1 as f32).contains(&y)
}

unsafe fn move_by(game: Game, battle: &Battle, from: [f32; 2], by: [f32; 2]) {
    let settings = glide::settings();
    let speed = settings.drag_speed as f32
        / if settings.drag_inverted {
            -100.0
        } else {
            100.0
        };
    let [x, y] = from;
    let height = game::read::<f32>(battle.interface + POINTER_GROUND_HEIGHT);
    let to_world: unsafe extern "thiscall" fn(
        usize,
        *const [f32; 3],
        *mut [f32; 3],
    ) -> *const [f32; 3] = core::mem::transmute(game.exe + game::SCREEN_TO_WORLD);
    let ground = |x: f32, y: f32| {
        let (screen, mut direction) = ([x, y, 0.0], [0.0; 3]);
        let origin = *to_world(battle.camera, &screen, &mut direction);
        ground_at(origin, direction, height)
    };
    // The ground that was under the pointer has to end up under where the
    // pointer would be now.
    let (Some(from), Some(to)) = (ground(x, y), ground(x + by[0] * speed, y + by[1] * speed))
    else {
        return;
    };
    let by = [from.0 - to.0, from.1 - to.1];
    for place in [POSITION, AIM] {
        let at = battle.camera + place;
        let now = game::read::<[f32; 2]>(at);
        core::ptr::write_unaligned(at as *mut [f32; 2], [now[0] + by[0], now[1] + by[1]]);
    }
    core::ptr::write_unaligned((battle.camera + FOLLOWED_UNIT) as *mut u32, 0);
}

/// Where the position of the battle's arrow is, while there is a battle.
pub unsafe fn arrow(game: Game) -> Option<usize> {
    let interface = game::read::<usize>(game.exe + game::BATTLE_UI);
    (interface != 0).then_some(interface + POINTER)
}

/// Move the map while the middle button is held: the ground at `from` on the
/// screen goes along `by`. Returns whether it is being moved.
pub unsafe fn drag(game: Game, held: bool, from: [f32; 2], by: [f32; 2]) -> bool {
    let held = held && glide::settings().middle_drag;
    let pressed = !HELD.swap(held, Relaxed) && held;
    let battle = if held { battle(game) } else { None };
    let dragging = match &battle {
        Some(battle) => DRAGGING.load(Relaxed) || (pressed && on_battlefield(game, battle)),
        None => false,
    };
    // On its first frame the drag only takes hold.
    let going = DRAGGING.swap(dragging, Relaxed) && dragging;
    if let (true, Some(battle)) = (going && by != [0.0; 2], &battle) {
        move_by(game, battle, from, by);
    }
    dragging
}

/// The mouse is not the game's for now.
pub unsafe fn release(game: Game) {
    HELD.store(false, Relaxed);
    DRAGGING.store(false, Relaxed);
    scroll_at_edges(game, false);
}

pub unsafe fn scroll_at_edges(game: Game, on: bool) {
    let on = on && glide::settings().edge_scroll && !DRAGGING.load(Relaxed);
    let margin = if on { EDGE } else { NO_EDGE };
    core::ptr::write_unaligned((game.exe + game::EDGE_MARGIN) as *mut i32, margin);
}

unsafe fn set_farthest(game: Game, percent: u32) {
    let (set, code) = (game.exe + FARTHEST_SET.0, FARTHEST_SET.1);
    let places = [game.exe + FARTHEST_COMPARED, set + code.len()];
    let farthest = FARTHEST * percent as f32 / 100.0;
    let known = |&at: &usize| [FARTHEST, farthest].contains(&game::read::<f32>(at));
    if game::read::<[u8; 6]>(set) == code && places.iter().all(known) {
        for at in places {
            game::patch(at, farthest);
        }
        log::write(&format!("camera: zooms out to {percent}%"));
    }
}

pub unsafe fn install(game: Game) {
    scroll_at_edges(game, true);
    set_farthest(game, glide::settings().zoom_out);
}
