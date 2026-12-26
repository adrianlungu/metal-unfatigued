//! The window, in plain Win32: it has to run on whatever runs the game.
use core::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use unfatigued_core::install::{self, Files};
use unfatigued_core::players;
use unfatigued_core::release::NAME_AND_VERSION;
use unfatigued_core::settings::{Mode, Settings};

const MOD: &[u8] = include_bytes!(env!("UNFATIGUED_MOD"));
const GLIDEVK: &[u8] = include_bytes!(env!("UNFATIGUED_GLIDEVK"));

/// This program itself, which is installed too.
pub fn this_program() -> Vec<u8> {
    std::env::current_exe()
        .and_then(std::fs::read)
        .unwrap_or_default()
}

pub fn files(this: &[u8]) -> Files<'_> {
    Files {
        the_mod: MOD,
        glidevk: GLIDEVK,
        setup: this,
    }
}

type Procedure = unsafe extern "system" fn(isize, u32, usize, isize) -> isize;

#[repr(C)]
struct Class {
    style: u32,
    procedure: Procedure,
    extra: [i32; 2],
    instance: usize,
    icon: isize,
    cursor: isize,
    background: isize,
    menu: *const u16,
    name: *const u16,
}

#[repr(C)]
struct Message {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    point: [i32; 2],
}

#[repr(C)]
struct Browse {
    owner: isize,
    root: usize,
    name: *mut u16,
    title: *const u16,
    flags: u32,
    callback: usize,
    parameter: isize,
    image: i32,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const Class) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        text: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: isize,
        id: isize,
        instance: usize,
        parameter: usize,
    ) -> isize;
    fn DefWindowProcW(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> isize;
    fn GetMessageW(message: *mut Message, hwnd: isize, first: u32, last: u32) -> i32;
    fn IsDialogMessageW(hwnd: isize, message: *mut Message) -> i32;
    fn TranslateMessage(message: *const Message) -> i32;
    fn DispatchMessageW(message: *const Message) -> isize;
    fn PostQuitMessage(code: i32);
    fn DestroyWindow(hwnd: isize) -> i32;
    fn SendMessageW(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> isize;
    fn GetDlgItem(hwnd: isize, id: i32) -> isize;
    fn GetWindowTextW(hwnd: isize, text: *mut u16, length: i32) -> i32;
    fn SetWindowTextW(hwnd: isize, text: *const u16) -> i32;
    fn EnableWindow(hwnd: isize, enable: i32) -> i32;
    fn LoadCursorW(instance: usize, name: usize) -> isize;
    fn LoadIconW(instance: usize, name: usize) -> isize;
    fn AdjustWindowRectEx(rect: *mut [i32; 4], style: u32, menu: i32, ex_style: u32) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetSysColorBrush(index: i32) -> isize;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        precision: u32,
        clip: u32,
        quality: u32,
        family: u32,
        face: *const u16,
    ) -> isize;
}

#[link(name = "shell32")]
extern "system" {
    fn SHBrowseForFolderW(browse: *mut Browse) -> usize;
    fn SHGetPathFromIDListW(list: usize, path: *mut u16) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    fn OleInitialize(reserved: usize) -> i32;
    fn CoTaskMemFree(memory: usize);
}

#[link(name = "comctl32")]
extern "system" {
    fn InitCommonControls();
}

#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        key: usize,
        path: *const u16,
        name: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
}

const FOLDER: i32 = 100;
const BROWSE: i32 = 101;
const SCREEN: i32 = 102;
const INTERFACE: i32 = 103;
const DRAG: i32 = 104;
const EDGE: i32 = 105;
const INSTALL: i32 = 106;
const REMOVE: i32 = 107;
const STATUS: i32 = 108;
const PLAYERS: i32 = 109;
const UPDATE: i32 = 110;
const SMOOTH: i32 = 111;
const GROUND: i32 = 112;

const MODES: [(Mode, &str); 3] = [
    (Mode::Auto, "Automatic"),
    (Mode::FullScreen, "Full screen"),
    (Mode::Window, "Window"),
];
/// The last one is limited by the largest screen the game can draw.
const HEIGHTS: [(u32, &str); 3] = [(600, "Large"), (720, "Medium"), (1200, "Small")];

static CHOSEN: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn from_wide(text: &[u16]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

fn registry_text(path: &str, name: &str) -> Option<String> {
    const LOCAL_MACHINE: usize = 0x8000_0002;
    const TEXT: u32 = 2;
    let (path, name) = (wide(path), wide(name));
    let mut data = [0u16; 1024];
    let mut size = core::mem::size_of_val(&data) as u32;
    // SAFETY: `size` is the size of `data` in bytes.
    let result = unsafe {
        RegGetValueW(
            LOCAL_MACHINE,
            path.as_ptr(),
            name.as_ptr(),
            TEXT,
            core::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (result == 0).then(|| from_wide(&data))
}

/// The game's folder: the one this program is in, or where it was installed.
fn find_game() -> Option<PathBuf> {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf));
    let gog = registry_text(r"SOFTWARE\GOG.com\Games\1769957642", "path").map(PathBuf::from);
    let game = registry_text(r"SOFTWARE\Psygnosis\Metal Fatigue", "path").map(PathBuf::from);
    [beside, gog, game]
        .into_iter()
        .flatten()
        .find(|folder| install::check_game(folder).is_ok())
}

unsafe fn item(hwnd: isize, id: i32) -> isize {
    GetDlgItem(hwnd, id)
}

unsafe fn set_text(hwnd: isize, id: i32, text: &str) {
    SetWindowTextW(item(hwnd, id), wide(text).as_ptr());
}

unsafe fn text(hwnd: isize, id: i32) -> String {
    let mut text = [0u16; 512];
    GetWindowTextW(item(hwnd, id), text.as_mut_ptr(), text.len() as i32);
    from_wide(&text)
}

unsafe fn is_checked(hwnd: isize, id: i32) -> bool {
    const BM_GETCHECK: u32 = 0xf0;
    SendMessageW(item(hwnd, id), BM_GETCHECK, 0, 0) == 1
}

unsafe fn check(hwnd: isize, id: i32, on: bool) {
    const BM_SETCHECK: u32 = 0xf1;
    SendMessageW(item(hwnd, id), BM_SETCHECK, usize::from(on), 0);
}

unsafe fn selected(hwnd: isize, id: i32) -> usize {
    const CB_GETCURSEL: u32 = 0x147;
    SendMessageW(item(hwnd, id), CB_GETCURSEL, 0, 0).max(0) as usize
}

unsafe fn select(hwnd: isize, id: i32, index: usize) {
    const CB_SETCURSEL: u32 = 0x14e;
    SendMessageW(item(hwnd, id), CB_SETCURSEL, index, 0);
}

unsafe fn show_folder(hwnd: isize, folder: Option<PathBuf>, status: Option<&str>) {
    let problem = match &folder {
        Some(folder) => install::check_game(folder).err(),
        None => Some(install::Error::NoGame),
    };
    let installed = folder.as_deref().is_some_and(install::is_installed);
    let settings = folder.as_deref().map(install::settings).unwrap_or_default();
    let mode = MODES.iter().position(|(mode, _)| *mode == settings.mode);
    select(hwnd, SCREEN, mode.unwrap_or(0));
    let height = HEIGHTS
        .iter()
        .rposition(|(height, _)| *height <= settings.interface_height);
    select(hwnd, INTERFACE, height.unwrap_or(0));
    check(hwnd, SMOOTH, settings.smooth_picture);
    check(hwnd, GROUND, settings.new_ground);
    check(hwnd, DRAG, settings.middle_drag);
    check(hwnd, EDGE, settings.edge_scroll);
    check(hwnd, UPDATE, settings.auto_update);
    set_text(hwnd, PLAYERS, &players::list(&settings.players, ", "));
    set_text(
        hwnd,
        FOLDER,
        &folder
            .as_ref()
            .map(|folder| folder.display().to_string())
            .unwrap_or_default(),
    );
    set_text(hwnd, INSTALL, if installed { "Save" } else { "Install" });
    EnableWindow(item(hwnd, INSTALL), i32::from(problem.is_none()));
    EnableWindow(item(hwnd, REMOVE), i32::from(installed));
    let status = match (&problem, &folder) {
        (Some(_), None) => "Choose the folder Metal Fatigue is in.".into(),
        (Some(problem), Some(_)) => problem.to_string(),
        (None, _) => status.unwrap_or_default().into(),
    };
    set_text(hwnd, STATUS, &status);
    if let Ok(mut chosen) = CHOSEN.lock() {
        *chosen = folder;
    }
}

unsafe fn browse(hwnd: isize) -> Option<PathBuf> {
    const FOLDERS_ONLY_NEW_STYLE: u32 = 0x41;
    let title = wide("Choose the folder Metal Fatigue is in.");
    let mut name = [0u16; 260];
    let mut browse = Browse {
        owner: hwnd,
        root: 0,
        name: name.as_mut_ptr(),
        title: title.as_ptr(),
        flags: FOLDERS_ONLY_NEW_STYLE,
        callback: 0,
        parameter: 0,
        image: 0,
    };
    let list = SHBrowseForFolderW(&mut browse);
    if list == 0 {
        return None;
    }
    let mut path = [0u16; 1024];
    let found = SHGetPathFromIDListW(list, path.as_mut_ptr()) != 0;
    CoTaskMemFree(list);
    found.then(|| PathBuf::from(from_wide(&path)))
}

unsafe fn clicked(hwnd: isize, id: i32) {
    if id == BROWSE {
        if let Some(folder) = browse(hwnd) {
            show_folder(hwnd, Some(folder), None);
        }
        return;
    }
    let Some(folder) = CHOSEN.lock().ok().and_then(|chosen| chosen.clone()) else {
        return;
    };
    let (result, done) = match id {
        INSTALL => {
            let was_installed = install::is_installed(&folder);
            let before = install::settings(&folder);
            let height = HEIGHTS[selected(hwnd, INTERFACE).min(HEIGHTS.len() - 1)].0;
            let settings = Settings {
                mode: MODES[selected(hwnd, SCREEN).min(MODES.len() - 1)].0,
                interface_height: height,
                smooth_picture: is_checked(hwnd, SMOOTH),
                new_ground: is_checked(hwnd, GROUND),
                middle_drag: is_checked(hwnd, DRAG),
                edge_scroll: is_checked(hwnd, EDGE),
                auto_update: is_checked(hwnd, UPDATE),
                players: players::parse(&text(hwnd, PLAYERS)),
                ..before
            };
            (
                install::install(&folder, &files(&this_program()), &settings),
                if was_installed {
                    "Saved."
                } else {
                    "Installed."
                },
            )
        }
        REMOVE => (install::remove(&folder), "Removed."),
        _ => return,
    };
    match result {
        Ok(()) => show_folder(hwnd, Some(folder), Some(done)),
        Err(error) => set_text(hwnd, STATUS, &error.to_string()),
    }
}

unsafe extern "system" fn procedure(
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    const WM_DESTROY: u32 = 2;
    const WM_CLOSE: u32 = 0x10;
    const WM_COMMAND: u32 = 0x111;
    match message {
        WM_COMMAND if wparam >> 16 == 0 && lparam != 0 => {
            clicked(hwnd, (wparam & 0xffff) as i32);
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

pub fn show() {
    const CHILD: u32 = 0x5000_0000; // child, visible
    const TAB: u32 = 0x0001_0000;
    const WINDOW: u32 = 0x10ca_0000; // visible, caption, close, minimise
    const LIST: u32 = CHILD | TAB | 0x0020_0003; // drop-down list, scroll bar
    const CHECK: u32 = CHILD | TAB | 3;
    const BUTTON: u32 = CHILD | TAB;
    const SUNKEN: u32 = 0x200;
    const PATH: u32 = CHILD | 0x80 | 0x800 | TAB; // scrolls, read-only
    const INPUT: u32 = CHILD | 0x80 | TAB; // scrolls
    const BUTTON_FACE: i32 = 15;
    const W: i32 = 440;
    const H: i32 = 392;

    // SAFETY: ordinary window creation. Every string outlives its call, and
    // the window procedure only runs on this thread.
    unsafe {
        OleInitialize(0);
        InitCommonControls();
        let class = wide("MetalUnfatiguedSetup");
        RegisterClassW(&Class {
            style: 0,
            procedure,
            extra: [0; 2],
            instance: 0,
            icon: LoadIconW(0, 32512),
            cursor: LoadCursorW(0, 32512),
            background: GetSysColorBrush(BUTTON_FACE),
            menu: core::ptr::null(),
            name: class.as_ptr(),
        });
        let mut outer = [0, 0, W, H];
        AdjustWindowRectEx(&mut outer, WINDOW, 0, 0);
        let (width, height) = (outer[2] - outer[0], outer[3] - outer[1]);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide(NAME_AND_VERSION).as_ptr(),
            WINDOW,
            (GetSystemMetrics(0) - width) / 2,
            (GetSystemMetrics(1) - height) / 3,
            width,
            height,
            0,
            0,
            0,
            0,
        );
        let font = CreateFontW(
            -12,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Tahoma").as_ptr(),
        );
        let add = |class: &str, text: &str, style: u32, edge: u32, id: i32, at: [i32; 4]| {
            const WM_SETFONT: u32 = 0x30;
            let control = CreateWindowExW(
                edge,
                wide(class).as_ptr(),
                wide(text).as_ptr(),
                style,
                at[0],
                at[1],
                at[2],
                at[3],
                hwnd,
                id as isize,
                0,
                0,
            );
            SendMessageW(control, WM_SETFONT, font as usize, 1);
            control
        };
        add("STATIC", "Game folder", CHILD, 0, 0, [16, 20, 100, 18]);
        add("EDIT", "", PATH, SUNKEN, FOLDER, [120, 16, 214, 23]);
        add("BUTTON", "Browse…", BUTTON, 0, BROWSE, [342, 15, 82, 25]);
        add("STATIC", "Screen", CHILD, 0, 0, [16, 56, 100, 18]);
        let screen = add("COMBOBOX", "", LIST, 0, SCREEN, [120, 52, 160, 200]);
        add("STATIC", "Interface size", CHILD, 0, 0, [16, 90, 100, 18]);
        let size = add("COMBOBOX", "", LIST, 0, INTERFACE, [120, 86, 160, 200]);
        let smooth = "Smooth picture";
        add("BUTTON", smooth, CHECK, 0, SMOOTH, [120, 122, 300, 20]);
        let ground = "New ground textures";
        add("BUTTON", ground, CHECK, 0, GROUND, [120, 146, 300, 20]);
        let drag = "Drag the map with the middle mouse button";
        add("BUTTON", drag, CHECK, 0, DRAG, [120, 170, 300, 20]);
        let edge = "Scroll at the edges of the screen";
        add("BUTTON", edge, CHECK, 0, EDGE, [120, 194, 300, 20]);
        let update = "Update automatically";
        add("BUTTON", update, CHECK, 0, UPDATE, [120, 218, 300, 20]);
        add("STATIC", "Players' IPs", CHILD, 0, 0, [16, 252, 100, 18]);
        add("EDIT", "", INPUT, SUNKEN, PLAYERS, [120, 248, 304, 23]);
        add("STATIC", "Problem report", CHILD, 0, 0, [16, 284, 100, 18]);
        // The keys are in the mod's `report.rs`.
        let keys = "Ctrl+Shift+B in a battle";
        add("STATIC", keys, CHILD, 0, 0, [120, 284, 304, 18]);
        add("STATIC", "", CHILD, 0, STATUS, [16, 310, 408, 34]);
        add(
            "BUTTON",
            "Install",
            BUTTON | 1,
            0,
            INSTALL,
            [246, 352, 86, 27],
        );
        add("BUTTON", "Remove", BUTTON, 0, REMOVE, [338, 352, 86, 27]);

        const CB_ADDSTRING: u32 = 0x143;
        let options = |list: isize, names: &[&str]| {
            for name in names {
                SendMessageW(list, CB_ADDSTRING, 0, wide(name).as_ptr() as isize);
            }
        };
        options(screen, &MODES.map(|(_, name)| name));
        options(size, &HEIGHTS.map(|(_, name)| name));
        show_folder(hwnd, find_game(), None);

        let mut message = core::mem::zeroed();
        while GetMessageW(&mut message, 0, 0, 0) > 0 {
            if IsDialogMessageW(hwnd, &mut message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}
