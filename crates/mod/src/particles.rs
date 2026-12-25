//! Skips a particle that would crash the game.
//!
//! Rosetta 2 can get a comparison wrong when a signal interrupts it. The
//! renderer then draws a particle that was never set up, and reads a colour
//! through a pointer that is not one. GlideVK removes the usual cause and has
//! this same guard, but only for the first copy of the renderer: after the
//! game's options change, there is a new one elsewhere.
use crate::game::{self, Game};
use crate::log;
use crate::win32::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Once;

/// `mov eax, [ecx + eax*4]`: reads a particle's colour from its table.
const COLOUR_READ: (usize, [u8; 3]) = (0xfe3d, [0x8b, 0x04, 0x81]);
/// The end of the loop over the particles, which expects the particle system in
/// `ecx` and an empty x87 stack.
const NEXT: (usize, [u8; 10]) = (
    0x1_0025,
    [0x8b, 0x44, 0x24, 0x14, 0x8b, 0x11, 0x40, 0x83, 0xc5, 0x38],
);
/// Where the loop keeps the particle system, from `esp`.
const PARTICLE_SYSTEM: usize = 0x18;

static GUARDED: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn skip(pointers: *mut ExceptionPointers) -> i32 {
    const ACCESS_VIOLATION: u32 = 0xc000_0005;
    const CONTINUE_EXECUTION: i32 = -1;
    const CONTINUE_SEARCH: i32 = 0;
    let (record, context) = (&*(*pointers).record, &mut *(*pointers).context);
    if record.code != ACCESS_VIOLATION || context.eip as usize != GUARDED.load(Relaxed) {
        return CONTINUE_SEARCH;
    }
    context.ecx = game::read(context.esp as usize + PARTICLE_SYSTEM);
    context.eip += (NEXT.0 - COLOUR_READ.0) as u32;
    // Drop the one value in use: under Rosetta the x87 stack comes back in
    // another order after an exception.
    context.x87_status = 0;
    context.x87_tags = 0xffff;
    context.fxsave_status = 0;
    context.fxsave_tags = 0;
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if !LOGGED.swap(true, Relaxed) {
        log::write("particles: skipped one that would have crashed the game");
    }
    CONTINUE_EXECUTION
}

pub unsafe fn guard(game: Game) {
    let read = game.renderer + COLOUR_READ.0;
    if game::read::<[u8; 3]>(read) != COLOUR_READ.1
        || game::read::<[u8; 10]>(game.renderer + NEXT.0) != NEXT.1
    {
        return;
    }
    GUARDED.store(read, Relaxed);
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        AddVectoredExceptionHandler(1, skip);
    });
}
