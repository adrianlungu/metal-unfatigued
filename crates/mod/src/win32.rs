//! The few Windows functions the mod uses.
use core::ffi::{c_char, c_void};

pub type Rect = [i32; 4];

#[repr(C)]
pub struct MonitorInfo {
    pub size: u32,
    pub monitor: Rect,
    pub work: Rect,
    pub flags: u32,
}

/// `EXCEPTION_RECORD`.
#[repr(C)]
pub struct ExceptionRecord {
    pub code: u32,
    pub flags: u32,
    pub next: usize,
    pub address: usize,
    pub count: u32,
    pub information: [u32; 15],
}

/// A 32-bit `CONTEXT`, up to the x87 state as `fxsave` lays it out.
#[repr(C)]
pub struct Context {
    pub flags_and_debug: [u32; 7],
    pub x87_control: u32,
    pub x87_status: u32,
    pub x87_tags: u32,
    pub x87_rest_and_segments: [u32; 29],
    pub edi: u32,
    pub esi: u32,
    pub ebx: u32,
    pub edx: u32,
    pub ecx: u32,
    pub eax: u32,
    pub ebp: u32,
    pub eip: u32,
    pub cs: u32,
    pub eflags: u32,
    pub esp: u32,
    pub ss: u32,
    pub fxsave_control: u16,
    pub fxsave_status: u16,
    pub fxsave_tags: u16,
}
const _: () = {
    assert!(core::mem::offset_of!(Context, eip) == 0xb8);
    assert!(core::mem::offset_of!(Context, fxsave_control) == 0xcc);
};

impl Context {
    pub fn registers(&self) -> [u32; 12] {
        [
            self.edi,
            self.esi,
            self.ebx,
            self.edx,
            self.ecx,
            self.eax,
            self.ebp,
            self.eip,
            self.cs,
            self.eflags,
            self.esp,
            self.ss,
        ]
    }
}

#[repr(C)]
pub struct ExceptionPointers {
    pub record: *mut ExceptionRecord,
    pub context: *mut Context,
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetLastError() -> u32;
    pub fn GetCurrentThreadId() -> u32;
    pub fn OpenThread(access: u32, inherit: i32, id: u32) -> isize;
    pub fn SuspendThread(thread: isize) -> u32;
    pub fn ResumeThread(thread: isize) -> u32;
    pub fn GetThreadContext(thread: isize, context: *mut u32) -> i32;
    pub fn SetLastError(error: u32);
    pub fn AddVectoredExceptionHandler(
        first: u32,
        handler: unsafe extern "system" fn(*mut ExceptionPointers) -> i32,
    ) -> usize;
    pub fn GetModuleHandleA(name: *const c_char) -> usize;
    pub fn GetModuleHandleExA(flags: u32, address: *const c_char, module: *mut usize) -> i32;
    pub fn GetModuleFileNameA(module: usize, name: *mut u8, size: u32) -> u32;
    pub fn LoadLibraryA(name: *const c_char) -> usize;
    pub fn GetProcAddress(module: usize, name: *const c_char) -> usize;
    pub fn VirtualProtect(at: *mut c_void, size: usize, protect: u32, old: *mut u32) -> i32;
    pub fn IsBadReadPtr(at: *const c_void, size: usize) -> i32;
    pub fn SetUnhandledExceptionFilter(filter: usize) -> usize;
    pub fn ExitProcess(code: u32) -> !;
}

#[link(name = "user32")]
extern "system" {
    pub fn MessageBoxA(owner: isize, text: *const c_char, title: *const c_char, kind: u32) -> i32;
    pub fn GetWindowLongA(hwnd: isize, index: i32) -> i32;
    pub fn SetWindowLongA(hwnd: isize, index: i32, value: i32) -> i32;
    pub fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
    pub fn DefWindowProcA(hwnd: isize, message: u32, wide: usize, long: isize) -> isize;
    pub fn CallWindowProcA(
        procedure: usize,
        hwnd: isize,
        message: u32,
        wide: usize,
        long: isize,
    ) -> isize;
    pub fn SetWindowTextA(hwnd: isize, text: *const c_char) -> i32;
    pub fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    pub fn ClientToScreen(hwnd: isize, point: *mut [i32; 2]) -> i32;
    pub fn GetCursorPos(point: *mut [i32; 2]) -> i32;
    pub fn SetCursor(cursor: isize) -> isize;
    pub fn LoadCursorA(module: usize, name: usize) -> isize;
    pub fn SetClassLongA(hwnd: isize, index: i32, value: i32) -> u32;
    pub fn AdjustWindowRectEx(rect: *mut Rect, style: u32, menu: i32, ex_style: u32) -> i32;
    pub fn SetWindowPos(
        hwnd: isize,
        after: isize,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
    pub fn GetForegroundWindow() -> isize;
    pub fn GetAsyncKeyState(key: i32) -> i16;
    pub fn MonitorFromWindow(hwnd: isize, flags: u32) -> isize;
    pub fn GetMonitorInfoA(monitor: isize, info: *mut MonitorInfo) -> i32;
}
