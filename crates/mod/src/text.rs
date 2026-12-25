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
    draw(SCALED_FONT.1, font, a, b, c)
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
