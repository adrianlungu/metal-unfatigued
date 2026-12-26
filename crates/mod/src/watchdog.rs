//! Says in the log where the game is when it stops showing frames.
//!
//! Nothing else tells: a game that hangs writes no crash report, and on the
//! player's computer nobody can look inside.
use crate::win32::*;
use crate::{background, crash, game, glide, ground, log};
use std::fmt::Write;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Once;
use std::time::Duration;

/// Loading a battle takes a few seconds without a frame.
const SECONDS: u32 = 12;
const REPORTS: u32 = 4;
const STACK: usize = 3000;

static FRAMES: AtomicU32 = AtomicU32::new(0);

pub fn frame() {
    FRAMES.fetch_add(1, Relaxed);
}

/// Where a thread is, and the code addresses on its stack.
unsafe fn describe(thread: isize) -> String {
    const CONTROL_AND_INTEGER: u32 = 0x1_0003;
    // `CONTEXT` is 716 bytes on 32-bit Windows.
    let mut context = [0u32; 179];
    context[0] = CONTROL_AND_INTEGER;
    let mut stack = vec![0u32; STACK];
    // Between these two, nothing here may wait for what the thread holds:
    // no memory, no loader.
    if SuspendThread(thread) == u32::MAX {
        return "it cannot be looked at".into();
    }
    let known = GetThreadContext(thread, context.as_mut_ptr()) != 0;
    let mut count = 0;
    if known {
        let esp = context[0xc4 / 4] as usize;
        while count < STACK && IsBadReadPtr((esp + count * 4) as *const _, 4) == 0 {
            stack[count] = core::ptr::read_unaligned((esp + count * 4) as *const u32);
            count += 1;
        }
    }
    ResumeThread(thread);
    if !known {
        return "its state cannot be read".into();
    }
    let name = |at: u32| crash::name(at as usize);
    let at = context[0xb8 / 4];
    let mut text = name(at).unwrap_or_else(|| format!("{at:#x}"));
    let callers = stack[..count].iter().filter(|&&value| value >= 0x1_0000);
    for caller in callers.filter_map(|&value| name(value)).take(40) {
        let _ = write!(text, " < {caller}");
    }
    text
}

fn watch(thread: isize) {
    let (mut seen, mut still, mut reports) = (0, 0, 0);
    while reports < REPORTS {
        std::thread::sleep(Duration::from_secs(1));
        let frames = FRAMES.load(Relaxed);
        // SAFETY: it only reads the game's window, once the game is known.
        let waits = game::find()
            .is_some_and(|game| unsafe { !glide::windowed() && !background::in_front(game) });
        if frames != seen || waits {
            if still > SECONDS {
                log::write(&format!("watchdog: goes on after {still} s"));
            }
            (seen, still) = (frames, 0);
            continue;
        }
        still += 1;
        if still.is_multiple_of(SECONDS) {
            reports += 1;
            // SAFETY: the handle is the game's main thread, which lives as long
            // as the process.
            let place = unsafe { describe(thread) };
            log::write(&format!(
                "watchdog: no frame for {still} s after {frames}; ground: {}; at {place}",
                ground::state()
            ));
        }
    }
}

/// From the game's main thread.
pub unsafe fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION
        let thread = OpenThread(0x2 | 0x8 | 0x40, 0, GetCurrentThreadId());
        if thread != 0 {
            let watchdog = std::thread::Builder::new().name("watchdog".into());
            let _ = watchdog.spawn(move || watch(thread));
        }
    });
}
