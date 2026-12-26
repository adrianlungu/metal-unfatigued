//! `metal-unfatigued-crash.txt`: where the game was when it crashed.
use crate::win32::*;
use std::fmt::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Once;

static PREVIOUS: AtomicUsize = AtomicUsize::new(0);

/// `module+offset` for an address inside one.
pub unsafe fn name(address: usize) -> Option<String> {
    const FROM_ADDRESS_UNCHANGED: u32 = 6;
    let mut module = 0;
    if GetModuleHandleExA(FROM_ADDRESS_UNCHANGED, address as *const _, &mut module) == 0 {
        return None;
    }
    let mut path = [0u8; 260];
    let length = GetModuleFileNameA(module, path.as_mut_ptr(), 260) as usize;
    let path = String::from_utf8_lossy(&path[..length.min(260)]).into_owned();
    let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
    Some(format!("{file}+{:#x}", address - module))
}

unsafe extern "system" fn report(pointers: *const ExceptionPointers) -> i32 {
    let (record, context) = (&*(*pointers).record, &*(*pointers).context);
    let at = name(record.address).unwrap_or_else(|| "outside any module".into());
    let mut text = format!(
        "Metal Unfatigued {}\r\ncode {:#010x} at {:#010x} {at}\r\n",
        env!("CARGO_PKG_VERSION"),
        record.code,
        record.address
    );
    let count = (record.count as usize).min(15);
    let _ = write!(text, "information {:x?}\r\n", &record.information[..count]);
    let names = [
        "edi", "esi", "ebx", "edx", "ecx", "eax", "ebp", "eip", "cs", "eflags", "esp", "ss",
    ];
    for (name, value) in names.iter().zip(context.registers()) {
        let _ = write!(text, "{name}={value:08x} ");
    }
    // Not every one is a caller, but the callers are among them.
    text.push_str("\r\ncode addresses on the stack:\r\n");
    let stack = context.esp as usize;
    let mut found = 0;
    for slot in (0..4096).map(|index| stack + index * 4) {
        if found == 60 || IsBadReadPtr(slot as *const _, 4) != 0 {
            break;
        }
        let value = core::ptr::read_unaligned(slot as *const usize);
        if value < 0x1_0000 {
            continue;
        }
        if let Some(name) = name(value) {
            let _ = write!(text, "  esp+{:#x} {name}\r\n", slot - stack);
            found += 1;
        }
    }
    let _ = std::fs::write("metal-unfatigued-crash.txt", text);

    match PREVIOUS.load(Relaxed) {
        0 => 0,
        previous => {
            let previous: unsafe extern "system" fn(*const ExceptionPointers) -> i32 =
                core::mem::transmute(previous);
            previous(pointers)
        }
    }
}

pub unsafe fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        PREVIOUS.store(
            SetUnhandledExceptionFilter(report as *const () as usize),
            Relaxed,
        );
    });
}
