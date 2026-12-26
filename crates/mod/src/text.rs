//! Sharper text. The game's letters are bitmaps about 12 pixels high. The
//! renderer loads them in the routines that draw text, so GlideVK is told when
//! those run, and magnifies what is loaded meanwhile with clean edges.
use crate::game::{self, Game};
use crate::{glide, log};

/// Where the two font classes keep their routine for drawing, and the routine.
const FONT: (usize, usize) = (0x2_ec18, 0xa540);
const SCALED_FONT: (usize, usize) = (0x2_ecc4, 0xac30);

type Draw = unsafe extern "thiscall" fn(usize, usize, usize, usize) -> usize;

unsafe fn draw(routine: usize, font: usize, a: usize, b: usize, c: usize) -> usize {
    let Some(game) = game::find() else { return 0 };
    let original: Draw = core::mem::transmute(game.renderer + routine);
    glide::text(true);
    let result = original(font, a, b, c);
    glide::text(false);
    result
}

unsafe extern "thiscall" fn draw_font(font: usize, a: usize, b: usize, c: usize) -> usize {
    draw(FONT.1, font, a, b, c)
}

unsafe extern "thiscall" fn draw_scaled(font: usize, a: usize, b: usize, c: usize) -> usize {
    let result = draw(SCALED_FONT.1, font, a, b, c);
    let text = game::read::<Text>(a);
    if text.at != 0 && game::read::<[f32; 2]>(text.at) == LAST_IN_MAIN_MENU {
        draw_version(&text, font, b, c);
    }
    result
}

/// A text in a menu, as its font gets it.
#[repr(C)]
#[derive(Clone, Copy)]
struct Text {
    before: [u32; 3],
    /// Its position on the menus' 640x480, as floats, and a third one.
    at: usize,
    unknown: u32,
    /// Red, green and blue, as floats.
    colour: usize,
    unknown2: [u32; 2],
    /// An object with the letters after its first 12 bytes.
    letters: usize,
    rest: [u32; 11],
}

/// "Intro", whatever the language.
const LAST_IN_MAIN_MENU: [f32; 2] = [42.0, 425.0];

/// The version of the mod, on the picture beside the main menu, so that players
/// can compare theirs.
unsafe fn draw_version(like: &Text, font: usize, b: usize, c: usize) {
    const AT: [f32; 2] = [334.0, 458.0];
    let mut letters = [0u8; 12 + 40];
    letters[..12].copy_from_slice(&game::read::<[u8; 12]>(like.letters));
    let version = log::version();
    let version = version.as_bytes();
    let length = version.len().min(39);
    letters[12..12 + length].copy_from_slice(&version[..length]);
    let mut at = game::read::<[f32; 3]>(like.at);
    at[..2].copy_from_slice(&AT);
    let text = Text {
        at: at.as_ptr() as usize,
        letters: letters.as_ptr() as usize,
        ..*like
    };
    draw(
        SCALED_FONT.1,
        font,
        core::ptr::from_ref(&text) as usize,
        b,
        c,
    );
}

pub unsafe fn install(game: Game) {
    if !glide::has_text() {
        log::write("text: this GlideVK cannot make it sharper");
        return;
    }
    let slots = [
        (FONT, draw_font as *const () as usize),
        (SCALED_FONT, draw_scaled as *const () as usize),
    ];
    let base = game.renderer;
    let known = slots.iter().all(|&((slot, routine), ours)| {
        let method = game::read::<usize>(base + slot);
        method == base + routine || method == ours
    });
    let done = known
        && slots
            .iter()
            .all(|&((slot, _), ours)| game::patch(base + slot, ours));
    log::write(if done {
        "text: sharper"
    } else {
        "text: left as it is"
    });
}
