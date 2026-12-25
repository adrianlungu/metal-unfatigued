//! Ctrl+Shift+B saves a screenshot and the state of every unit, to find out
//! why something looks wrong. It only reads from the game.
use crate::game::{self, Game};
use crate::win32::*;
use crate::{glide, log, screen};
use std::fmt::Write;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use unfatigued_core::picture;

const KEYS: [i32; 3] = [0x11, 0x10, b'B' as i32]; // Ctrl, Shift, B

/// Every unit by its number, and the player at this computer.
const UNITS: usize = 0x12_5274;
const UNIT_COUNT: usize = 0x1_0000;
const PLAYER: usize = 0x12_29b8;
/// Seconds of play, as a float.
const TIME: usize = 0x17_a028;

/// Offsets in a unit.
const OWNER: usize = 0x16;
const POSITION: usize = 0x154;
const MODEL: usize = 0x170;
const HIDDEN_ON_MAP: usize = 0x1fc;
/// `CRobot`. Its parts and their models are elsewhere, four of each.
const ROBOT: usize = 0xe_7e2c;
const ROBOT_PARTS: usize = 0x3a4;
const ROBOT_MODELS: usize = 0x3b4;
const ROBOT_SIZE: usize = 0x420;

/// Offsets in a model. An effect does the drawing in its place, and keeps the
/// one it replaced.
const COLOUR: usize = 0x14;
const MESH: usize = 0x1c;
const POSE: usize = 0x20;
const EFFECT: usize = 0x24;
const REPLACED_EFFECT: usize = 0x28;
const LAYER: usize = 0x34;
const MODEL_SIZE: usize = 0x4c;

/// Not every object is a unit with a model. A real effect has its class here.
const RENDERER_SIZE: usize = 0x10_0000;

/// Frames until the state is saved again, to see what changes.
const LATER: u32 = 60;

static HELD: AtomicBool = AtomicBool::new(false);
static COUNT: AtomicU32 = AtomicU32::new(0);
static WAIT: AtomicU32 = AtomicU32::new(0);

/// `count` words at `at`, or nothing if they cannot be read.
unsafe fn words(at: usize, count: usize) -> Vec<u32> {
    if at < 0x1_0000 || IsBadReadPtr(at as *const _, count * 4) != 0 {
        return Vec::new();
    }
    (0..count).map(|i| game::read(at + i * 4)).collect()
}

unsafe fn word(at: usize) -> usize {
    words(at, 1).first().map_or(0, |&value| value as usize)
}

/// An object of the renderer: its class, then what is in it.
unsafe fn object(text: &mut String, game: Game, name: &str, at: usize, count: usize) {
    if at != 0 {
        let class = word(at).wrapping_sub(game.renderer);
        let _ = write!(text, "    {name} {class:x}:");
        for value in words(at + 4, count) {
            let _ = write!(text, " {value:x}");
        }
        text.push_str("\r\n");
    }
}

unsafe fn model(text: &mut String, game: Game, name: &str, at: usize) {
    let _ = write!(text, "  {name}:");
    for value in words(at, MODEL_SIZE / 4) {
        let _ = write!(text, " {value:x}");
    }
    let _ = write!(text, " layer {:x} colour", word(word(at + LAYER)));
    for value in words(word(at + COLOUR), 3) {
        let _ = write!(text, " {}", f32::from_bits(value));
    }
    text.push_str("\r\n");
    object(text, game, "effect", word(at + EFFECT), 56);
    object(text, game, "replaced", word(at + REPLACED_EFFECT), 56);
    object(text, game, "pose", word(at + POSE), 31);
    object(text, game, "mesh", word(at + MESH), 7);
}

unsafe fn units(game: Game) -> String {
    let mut text = format!(
        "time {} player {} renderer {:x}\r\n",
        game::read::<f32>(game.exe + TIME),
        word(game.exe + PLAYER),
        game.renderer
    );
    for number in 0..UNIT_COUNT {
        let unit = game::read::<usize>(game.exe + UNITS + number * 4);
        if unit == 0 || words(unit, (HIDDEN_ON_MAP + 4) / 4).is_empty() {
            continue;
        }
        let class = word(unit).wrapping_sub(game.exe);
        let _ = write!(
            text,
            "{number} class {class:x} owner {} at {:?} hidden on map {}\r\n",
            game::read::<u16>(unit + OWNER),
            game::read::<[f32; 3]>(unit + POSITION),
            word(unit + HIDDEN_ON_MAP)
        );
        if class == ROBOT {
            for part in 0..4 {
                let class = word(word(unit + ROBOT_PARTS + part * 4)).wrapping_sub(game.exe);
                let name = format!("part {part} class {class:x}");
                model(&mut text, game, &name, word(unit + ROBOT_MODELS + part * 4));
            }
            text.push_str("  robot:");
            for value in words(unit, ROBOT_SIZE / 4) {
                let _ = write!(text, " {value:x}");
            }
            text.push_str("\r\n");
        } else if word(word(unit + MODEL + EFFECT)).wrapping_sub(game.renderer) < RENDERER_SIZE {
            model(&mut text, game, "model", unit + MODEL);
        }
    }
    text
}

fn pressed(game: Game) -> bool {
    // SAFETY: the window is only compared, and the keys are only looked at.
    let held = unsafe {
        GetForegroundWindow() == game::read::<isize>(game.exe + game::WINDOW)
            && KEYS.iter().all(|&key| GetAsyncKeyState(key) < 0)
    };
    !HELD.swap(held, Relaxed) && held
}

/// Once per frame, after it is shown.
pub fn frame() {
    let Some(game) = game::find() else { return };
    // SAFETY: `game` is the build the offsets are for, and this runs on the
    // game's main thread, between frames.
    unsafe {
        if WAIT.load(Relaxed) > 0 && WAIT.fetch_sub(1, Relaxed) == 1 {
            let path = format!("metal-unfatigued-report-{}.txt", COUNT.load(Relaxed));
            let first = std::fs::read_to_string(&path).unwrap_or_default();
            let _ = std::fs::write(
                &path,
                format!("{first}\r\nA moment later\r\n{}", units(game)),
            );
        }
        if !pressed(game) || WAIT.load(Relaxed) > 0 {
            return;
        }
        let used =
            |n: &u32| !std::path::Path::new(&format!("metal-unfatigued-report-{n}.txt")).exists();
        let count = (1..1000).find(used).unwrap_or(1000);
        let name = format!("metal-unfatigued-report-{count}");
        let (width, height) = screen::size(game);
        let saved = std::fs::write(
            format!("{name}.txt"),
            format!(
                "Metal Unfatigued {}\r\n{}",
                env!("CARGO_PKG_VERSION"),
                units(game)
            ),
        )
        .and_then(|()| {
            let pixels = glide::picture(width, height);
            std::fs::write(format!("{name}.bmp"), picture::bmp(width, height, &pixels))
        });
        match saved {
            Ok(()) => {
                COUNT.store(count, Relaxed);
                WAIT.store(LATER, Relaxed);
                screen::flash();
                log::write(&format!("report: saved {name}"));
            }
            Err(error) => log::write(&format!("report: could not be saved ({error})")),
        }
    }
}
