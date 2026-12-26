//! Draws the ground with the new materials of `unfatigued_core::ground`.
//!
//! The renderer draws the ground square by square: it binds the square's tile,
//! then draws two triangles. Right after the tile is bound, the mod tells
//! GlideVK to use its own picture of that place instead. Those are painted on
//! another thread when a place is first seen, so the original tile shows for a
//! moment. Nothing of it is stored.
use crate::game::{self, Game};
use crate::{glide, log};
use std::collections::{hash_map::Entry, HashMap};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use unfatigued_core::ground::{self, Grey, Map, Materials, SIDE, TILE};

static MATERIALS: &[u8] = include_bytes!("../ground.bin");

/// In `CRendBackground::Render`, the call that binds a square's tile, and what
/// it calls.
const BIND_CALL: usize = 0x5369;
const BIND: usize = 0x2050;
/// What `Render` has on its stack at that call.
const COLUMN: usize = 0x18;
const LEVEL: usize = 0x3c;
const BACKGROUND: usize = 0x40;
const ROW: usize = 0x64;
/// In a `CRendBackground`, as `u16`s.
const WIDTH: usize = 0x10;
const HEIGHT: usize = 0x12;
const BITS_PER_TEXEL: usize = 0x14;
/// In one of its levels: the number of tiles, the tiles and the squares, whose
/// first `u16` is a tile's number.
const TILE_COUNT: usize = 0x14;
const TILES: usize = 0x18;
const SQUARES: usize = 0x20;
const SQUARE_SIZE: usize = 0x34;
/// From a bound tile to its manager, from there to the palette in use, and in
/// that 256 colours as `0x00rrggbb`.
const MANAGER: usize = 0x8;
const PALETTE: usize = 0x1c;
const COLOURS: usize = 0x20;

/// Pictures kept, about 3 MB each.
const MOST_PICTURES: usize = 120;
/// Handing one to GlideVK takes a few milliseconds.
const PER_FRAME: usize = 1;
const MANY_CHANGED: u32 = 64;
/// Frames between reading a level and reading it again.
const REST: u32 = 60;
/// Threads: half of what the processor has, within this.
const PAINTERS: core::ops::RangeInclusive<usize> = 2..=5;

#[no_mangle]
static MU_GROUND_BIND: AtomicUsize = AtomicUsize::new(0);

// The tile is in ecx, and the caller's stack begins above the return address.
core::arch::global_asm!(
    ".globl _mu_ground_bind",
    "_mu_ground_bind:",
    "push ecx",
    "call dword ptr [_MU_GROUND_BIND]",
    "pop ecx",
    "lea eax, [esp + 4]",
    "push ecx",
    "push eax",
    "call _mu_ground_bound",
    "add esp, 8",
    "ret",
);

extern "C" {
    fn mu_ground_bind();
}

/// What a level of the map is known by.
#[derive(Clone, Copy, PartialEq)]
struct Identity {
    level: usize,
    tiles: usize,
    squares: usize,
    size: [usize; 2],
    palette: [u32; 256],
}

/// A level that is or was on screen.
struct Level {
    identity: Identity,
    /// Always in colour.
    map: Arc<(Map, [f32; 3])>,
    /// How the game shows it, while a base is built before the battle.
    grey: Option<Grey>,
    /// Tells its pictures apart from those of others. The same level in grey
    /// has the next number.
    number: u32,
    /// Whether the materials suit it.
    suits: bool,
}

/// A picture to paint: its key for GlideVK, and what it shows.
struct Order {
    key: u32,
    map: Arc<(Map, [f32; 3])>,
    place: [usize; 2],
    /// Wanted in grey, and under this key in colour for later.
    grey: Option<(Grey, u32)>,
}

#[derive(Default)]
struct Shared {
    orders: Vec<Order>,
    done: Vec<(u32, Vec<u8>)>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    orders: Vec::new(),
    done: Vec::new(),
});
static WAKE: Condvar = Condvar::new();

/// A picture that has been asked for.
struct Picture {
    /// The last frame it was used in.
    used: u32,
    /// Whether it has been on screen, not only near it.
    seen: bool,
    /// Whether GlideVK has it.
    ready: bool,
}

#[derive(Default)]
struct State {
    detail: usize,
    side: usize,
    levels: Vec<Level>,
    /// The level drawn last, and the frame its palette was compared in.
    current: Option<(usize, u32)>,
    next_number: u32,
    /// How many squares were drawn that are not as they were when the level
    /// was read, and the frame that was in.
    changed: u32,
    last_read: u32,
    greys: Vec<GreyPalette>,
    pictures: HashMap<u32, Picture>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static FRAME: AtomicU32 = AtomicU32::new(0);

type AddPicture = unsafe extern "system" fn(u32, u32, u32, u32, *const u8) -> i32;
type RemovePicture = unsafe extern "system" fn(u32);
type UsePicture = unsafe extern "system" fn(u32, u32, u32, u32) -> i32;

struct Functions {
    add: AddPicture,
    remove: RemovePicture,
    use_: UsePicture,
}

fn functions() -> Option<&'static Functions> {
    static FUNCTIONS: std::sync::OnceLock<Option<Functions>> = std::sync::OnceLock::new();
    FUNCTIONS
        .get_or_init(|| {
            let add = glide::own_function(c"_glidevkAddPicture@20", c"glidevkAddPicture");
            let remove = glide::own_function(c"_glidevkRemovePicture@4", c"glidevkRemovePicture");
            let use_ = glide::own_function(c"_glidevkUsePicture@16", c"glidevkUsePicture");
            // SAFETY: GlideVK's functions of those names have these signatures.
            (add != 0 && remove != 0 && use_ != 0).then(|| unsafe {
                Functions {
                    add: core::mem::transmute::<usize, AddPicture>(add),
                    remove: core::mem::transmute::<usize, RemovePicture>(remove),
                    use_: core::mem::transmute::<usize, UsePicture>(use_),
                }
            })
        })
        .as_ref()
}

/// What the game shows instead of a level's colours before the battle.
struct GreyPalette {
    colours: Vec<[u8; 3]>,
    shown: Vec<[u8; 3]>,
    how: Grey,
}

/// All that the game's maps have.
fn greys() -> Vec<GreyPalette> {
    let mut found: Vec<GreyPalette> = Vec::new();
    for map in std::fs::read_dir("TBD").into_iter().flatten().flatten() {
        let read = |name: &str| {
            let file = std::fs::read(map.path().join(name)).unwrap_or_default();
            ground::palettes(&file)
        };
        let pairs = read("BGpalette.tbd").into_iter();
        for (colours, shown) in pairs.zip(read("BGpaletteBW.tbd")) {
            if found.iter().any(|known| known.shown == shown) {
                continue;
            }
            if let Some(how) = Grey::between(&colours, &shown) {
                found.push(GreyPalette {
                    colours,
                    shown,
                    how,
                });
            }
        }
    }
    found
}

/// Paint what is asked for, for as long as the game runs.
fn work(materials: &Materials) {
    loop {
        let order = {
            let Ok(mut shared) = SHARED.lock() else {
                return;
            };
            loop {
                // The last one asked for is on screen now.
                if let Some(order) = shared.orders.pop() {
                    break order;
                }
                match WAKE.wait(shared) {
                    Ok(woken) => shared = woken,
                    Err(_) => return,
                }
            }
        };
        let (map, plain) = &*order.map;
        let [x, y] = order.place;
        let picture = ground::paint(map, *plain, materials, x, y);
        let Ok(mut shared) = SHARED.lock() else {
            return;
        };
        if let Some((grey, colour_key)) = order.grey {
            shared.done.push((order.key, grey.of(&picture)));
            shared.done.push((colour_key, picture));
        } else {
            shared.done.push((order.key, picture));
        }
    }
}

/// Read the materials and start painting, once.
fn start() -> bool {
    let Ok(mut state) = STATE.lock() else {
        return false;
    };
    if state.is_some() {
        return true;
    }
    let Some(materials) = Materials::read(MATERIALS) else {
        return false;
    };
    *state = Some(State {
        detail: materials.detail,
        side: materials.piece(),
        greys: greys(),
        ..State::default()
    });
    let materials = Arc::new(materials);
    let painters = std::thread::available_parallelism().map_or(0, |all| all.get() / 2);
    (0..painters.clamp(*PAINTERS.start(), *PAINTERS.end())).all(|_| {
        let materials = materials.clone();
        let painter = std::thread::Builder::new().name("ground".into());
        painter.spawn(move || work(&materials)).is_ok()
    })
}

/// Once for every copy of the renderer.
pub unsafe fn install(game: Game) {
    if !glide::settings().new_ground {
        return;
    }
    let call = game.renderer + BIND_CALL;
    let bind = game.renderer + BIND;
    let after = call + 5;
    let ours = mu_ground_bind as *const () as usize;
    // Ours already, if the same copy opens Glide again.
    let target = after.wrapping_add(game::read::<usize>(call + 1));
    let known = game::read::<u8>(call) == 0xe8 && (target == bind || target == ours);
    if !known || functions().is_none() || !start() {
        log::write("ground: left as it is");
        return;
    }
    if let Ok(mut state) = STATE.lock() {
        // Those levels were the old renderer's, and GlideVK may have been reset.
        if let Some(state) = state.as_mut() {
            state.levels.clear();
            state.current = None;
            state.pictures.clear();
        }
        if let Ok(mut shared) = SHARED.lock() {
            shared.orders.clear();
            shared.done.clear();
        }
    }
    MU_GROUND_BIND.store(bind, Relaxed);
    let done = game::patch(call + 1, ours.wrapping_sub(after));
    log::write(if done {
        "ground: new materials"
    } else {
        "ground: left as it is"
    });
}

unsafe fn identity(tile: usize, stack: usize) -> Option<Identity> {
    let level = game::read::<usize>(stack + LEVEL);
    let background = game::read::<usize>(stack + BACKGROUND);
    let word = |at: usize| usize::from(game::read::<u16>(background + at));
    let palette = game::read::<usize>(game::read::<usize>(tile + MANAGER) + PALETTE);
    (word(BITS_PER_TEXEL) == 8 && palette != 0).then(|| Identity {
        level,
        tiles: game::read(level + TILES),
        squares: game::read(level + SQUARES),
        size: [word(WIDTH), word(HEIGHT)],
        palette: game::read(palette + COLOURS),
    })
}

unsafe fn read_map(identity: &Identity) -> Map {
    let [width, height] = identity.size;
    let count = usize::from(game::read::<u16>(identity.level + TILE_COUNT));
    let square = |n: usize| game::read::<u16>(identity.squares + n * SQUARE_SIZE);
    let tiles = core::slice::from_raw_parts(identity.tiles as *const u8, count * TILE * TILE);
    Map {
        width,
        height,
        squares: (0..width * height).map(square).collect(),
        tiles: tiles.to_vec(),
        palette: identity
            .palette
            .iter()
            .map(|colour| [(colour >> 16) as u8, (colour >> 8) as u8, *colour as u8])
            .collect(),
    }
}

/// Find the level being drawn, or remember a new one.
unsafe fn level(state: &mut State, tile: usize, stack: usize) -> Option<usize> {
    let frame = FRAME.load(Relaxed);
    if let Some((index, seen)) = state.current {
        // The palette is only compared once in a frame.
        let same = state.levels[index].identity.level == game::read::<usize>(stack + LEVEL);
        if same && seen == frame {
            return Some(index);
        }
    }
    let identity = identity(tile, stack)?;
    let known = state.levels.iter().position(|l| l.identity == identity);
    let index = known.unwrap_or_else(|| {
        state.changed = 0;
        state.last_read = frame;
        let mut map = read_map(&identity);
        // The renderer leaves the first colour out.
        let mut greys = state.greys.iter();
        let grey = greys.find(|grey| grey.shown[1..] == map.palette[1..]);
        let grey = grey.map(|grey| {
            map.palette.clone_from(&grey.colours);
            grey.how
        });
        // Two palettes for each of three levels.
        if state.levels.len() == 6 {
            state.levels.remove(0);
        }
        // The pictures in colour may be there from when it was grey.
        let before = state.levels.iter().find(|level| {
            let was = Identity {
                palette: identity.palette,
                ..level.identity
            };
            was == identity && level.map.0.palette[1..] == map.palette[1..]
        });
        let (number, map) = match before {
            Some(level) => (level.number, level.map.clone()),
            None => {
                state.next_number += 2;
                let plain = map.plain();
                (state.next_number, Arc::new((map, plain)))
            }
        };
        state.levels.push(Level {
            identity,
            grey,
            number,
            suits: ground::suits(map.1),
            map,
        });
        state.levels.len() - 1
    });
    state.current = Some((index, frame));
    Some(index)
}

/// The renderer has bound the tile of a square and will draw it next.
#[no_mangle]
unsafe extern "C" fn mu_ground_bound(stack: usize, tile: usize) {
    let Some(functions) = functions() else { return };
    let Ok(mut state) = STATE.lock() else { return };
    let Some(state) = state.as_mut() else { return };
    let (column, row) = (
        game::read::<usize>(stack + COLUMN),
        game::read::<usize>(stack + ROW),
    );
    let Some(index) = level(state, tile, stack) else {
        return;
    };
    let level = &state.levels[index];
    let [width, height] = level.identity.size;
    if !level.suits || column >= width || row >= height {
        return;
    }
    let place = [column / SIDE, row / SIDE];
    let colour_key = |[x, y]: [usize; 2]| level.number << 16 | (y << 8 | x) as u32;
    let key_of = |place| colour_key(place) + (u32::from(level.grey.is_some()) << 16);
    let key = key_of(place);
    let frame = FRAME.load(Relaxed);
    let square = row * width + column;
    let shown = game::read::<u16>(level.identity.squares + square * SQUARE_SIZE);
    if shown != level.map.0.squares[square] {
        // Changed since it was read. Many at once are another map in the same
        // memory; a few show the original.
        state.changed += 1;
        if state.changed >= MANY_CHANGED && frame - state.last_read > REST {
            state.levels.clear();
            state.current = None;
        }
        return;
    }
    let seen = match state.pictures.get_mut(&key) {
        Some(picture) => {
            let first = !picture.seen;
            (picture.used, picture.seen) = (frame, true);
            let at = [column, row].map(|n| (n % SIDE * TILE) as u32);
            if picture.ready && (functions.use_)(key, at[0], at[1], TILE as u32) == 0 {
                // GlideVK has lost it.
                state.pictures.remove(&key);
                return;
            }
            !first
        }
        None => false,
    };
    if seen {
        return;
    }
    // This place now, and those around it before they come into view.
    let Ok(mut shared) = SHARED.lock() else {
        return;
    };
    let last = [width, height].map(|squares| (squares - 1) / SIDE);
    for y in place[1].saturating_sub(1)..=(place[1] + 1).min(last[1]) {
        for x in place[0].saturating_sub(1)..=(place[0] + 1).min(last[0]) {
            let (near, here) = ([x, y], [x, y] == place);
            let key = key_of(near);
            if let Some(waiting) = shared.orders.iter().position(|order| order.key == key) {
                if here {
                    let order = shared.orders.remove(waiting);
                    shared.orders.push(order);
                }
            } else if let Entry::Vacant(entry) = state.pictures.entry(key) {
                let order = Order {
                    key,
                    map: level.map.clone(),
                    place: near,
                    grey: level.grey.map(|grey| (grey, colour_key(near))),
                };
                if here {
                    shared.orders.push(order);
                } else {
                    shared.orders.insert(0, order);
                }
                entry.insert(Picture {
                    used: frame,
                    seen: here,
                    ready: false,
                });
                if level.grey.is_some() {
                    let later = Picture {
                        used: frame,
                        seen: false,
                        ready: false,
                    };
                    state.pictures.entry(colour_key(near)).or_insert(later);
                }
                WAKE.notify_one();
            }
        }
    }
}

/// For the log of a game that hangs. Never waits.
pub fn state() -> String {
    let state = match STATE.try_lock() {
        Ok(state) => state.as_ref().map_or("not in use".into(), |state| {
            let ready = state.pictures.values().filter(|p| p.ready).count();
            format!("{ready} of {} pictures", state.pictures.len())
        }),
        Err(_) => "busy".into(),
    };
    let shared = match SHARED.try_lock() {
        Ok(shared) => format!(
            "{} to paint, {} painted",
            shared.orders.len(),
            shared.done.len()
        ),
        Err(_) => "painters busy".into(),
    };
    format!("{state}, {shared}")
}

/// Once per frame, between frames: hand over what has been painted.
pub fn frame() {
    let Some(functions) = functions() else { return };
    let Ok(mut state) = STATE.lock() else { return };
    let Some(state) = state.as_mut() else { return };
    let frame = FRAME.fetch_add(1, Relaxed) + 1;
    let done: Vec<_> = match SHARED.lock() {
        Ok(mut shared) => {
            // What is on screen goes first.
            let seen = |key: &u32| state.pictures.get(key).is_some_and(|p| p.used + 2 > frame);
            shared.done.sort_by_key(|(key, _)| !seen(key));
            let count = shared.done.len().min(PER_FRAME);
            shared.done.drain(..count).collect()
        }
        Err(_) => return,
    };
    for (key, picture) in done {
        // Unless the renderer has been replaced since it was asked for.
        if let Some(entry) = state.pictures.get_mut(&key) {
            let (side, detail) = (state.side as u32, state.detail as u32);
            // SAFETY: the picture has that many pixels.
            entry.ready =
                unsafe { (functions.add)(key, side, side, detail, picture.as_ptr()) } != 0;
            static FIRST: AtomicU32 = AtomicU32::new(0);
            if !entry.ready && FIRST.fetch_add(1, Relaxed) == 0 {
                log::write("ground: GlideVK did not take a picture");
            }
        }
    }
    while state.pictures.len() > MOST_PICTURES {
        let ready = state.pictures.iter().filter(|(_, picture)| picture.ready);
        let oldest = ready.map(|(&key, picture)| (picture.used, key)).min();
        let Some((used, key)) = oldest else { return };
        if frame - used < 2 {
            return;
        }
        state.pictures.remove(&key);
        // SAFETY: it only forgets the picture.
        unsafe { (functions.remove)(key) };
    }
}
