//! Keeps units from becoming invisible.
//!
//! A unit's rotation sometimes becomes NaN, "not a number": most likely Rosetta 2
//! losing a value when a signal interrupts a calculation, as in `particles`. The
//! game turns a unit by adding to its rotation, so it stays NaN for good. The
//! unit lives on, but is not drawn and cannot be clicked. The torso of a robot
//! and the turret of a tank have their own rotation, and vanish by themselves.
//!
//! So the last good position and rotation of every unit is kept, and put back
//! after the frame in which one breaks.
use crate::game::{self, Game};
use crate::log;
use std::collections::HashMap;
use std::sync::Mutex;
use unfatigued_core::mend::mend;

/// Every unit by its number.
pub const ALL: usize = 0x12_5274;
pub const COUNT: usize = 0x1_0000;
/// Offsets in a unit: three floats each.
pub const POSITION: usize = 0x154;
pub const ROTATION: usize = 0x164;

/// The table has other objects too. What has a rotation has this method,
/// `CBasicGobject::GetRot`, in this slot.
const GET_ROTATION: usize = 0x3_0190;
const GET_ROTATION_SLOT: usize = 30 * 4;

/// Repairs to write to the log. It may happen often in a long battle.
const MOST_LOGGED: u32 = 50;

struct Good {
    unit: usize,
    position: [f32; 3],
    rotation: [f32; 3],
}

struct State {
    good: HashMap<usize, Good>,
    repairs: u32,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

unsafe fn mend_at(at: usize, good: &mut [f32; 3]) -> bool {
    let mut now = game::read::<[f32; 3]>(at);
    let mended = mend(&mut now, good);
    if mended {
        core::ptr::write_unaligned(at as *mut [f32; 3], now);
    }
    mended
}

/// Once per frame, on the game's main thread, between frames.
pub unsafe fn frame(game: Game) {
    let Ok(mut state) = STATE.lock() else { return };
    let state = state.get_or_insert_with(|| State {
        good: HashMap::new(),
        repairs: 0,
    });
    let table = core::slice::from_raw_parts((game.exe + ALL) as *const usize, COUNT);
    for (number, &unit) in table.iter().enumerate().filter(|(_, &unit)| unit != 0) {
        let class = game::read::<usize>(unit);
        if game::read::<usize>(class + GET_ROTATION_SLOT) != game.exe + GET_ROTATION {
            continue;
        }
        let good = state.good.entry(number).or_insert(Good {
            unit: 0,
            position: [f32::NAN; 3],
            rotation: [f32::NAN; 3],
        });
        if good.unit != unit {
            // Another unit has this number now.
            *good = Good {
                unit,
                position: [f32::NAN; 3],
                rotation: [f32::NAN; 3],
            };
        }
        let position = mend_at(unit + POSITION, &mut good.position);
        let rotation = mend_at(unit + ROTATION, &mut good.rotation);
        if position || rotation {
            state.repairs += 1;
            if state.repairs <= MOST_LOGGED {
                let what = if rotation { "rotation" } else { "position" };
                let time = game::read::<f32>(game.exe + game::TIME);
                let class = class - game.exe;
                log::write(&format!(
                    "units: repaired the {what} of {number} (class {class:x}) at {time:.1} s"
                ));
            }
        }
    }
}
