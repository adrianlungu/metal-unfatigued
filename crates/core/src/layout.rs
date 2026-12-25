//! Sizes and positions on screen.

/// The largest screen the game was made for. Its renderer has never had to
/// draw more ground than this, so the picture never asks for more.
pub const LARGEST: (u32, u32) = (1600, 1200);
/// The virtual screen the game lays its menus out on.
pub const MENU: (u32, u32) = (640, 480);

/// The screen size to give the game: `interface_height` lines in the shape of
/// `window`, so that nothing is stretched when it is drawn over the window.
pub fn game_size(window: (u32, u32), interface_height: u32) -> (u32, u32) {
    let (ww, wh) = (window.0.max(1) as u64, window.1.max(1) as u64);
    let mut h = u64::from(interface_height.min(LARGEST.1));
    let mut w = (h * ww + wh / 2) / wh;
    if w > u64::from(LARGEST.0) {
        w = u64::from(LARGEST.0);
        h = (w * wh + ww / 2) / ww;
    }
    // A narrower screen than the menus' would cut them off.
    let w = w.max(u64::from(MENU.0));
    let h = h.max(u64::from(MENU.1));
    ((w as u32) & !1, (h as u32) & !1)
}

/// A 16:9 window that leaves room around it on a screen of `work` pixels.
pub fn window_size(work: (u32, u32)) -> (u32, u32) {
    let (w, h) = (work.0 * 9 / 10, work.1 * 9 / 10);
    let (w, h) = if w * 9 > h * 16 {
        (h * 16 / 9, h)
    } else {
        (w, w * 9 / 16)
    };
    (w.max(MENU.0) & !1, h.max(360) & !1)
}

/// `size`, made smaller if needed to fit into `room` without changing its shape.
pub fn fit(size: (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let (w, h) = (u64::from(size.0.max(1)), u64::from(size.1.max(1)));
    let (rw, rh) = (u64::from(room.0.max(1)), u64::from(room.1.max(1)));
    if w <= rw && h <= rh {
        return size;
    }
    let (w, h) = if w * rh > h * rw {
        (rw, h * rw / w)
    } else {
        (w * rh / h, rh)
    };
    (w as u32, h as u32)
}

/// Where the menus go: one scale for both directions, centred.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuPlace {
    pub scale: (f32, f32),
    pub offset: (f32, f32),
}

impl MenuPlace {
    /// Unstretched and centred.
    pub fn centred(size: (u32, u32)) -> Self {
        let (w, h) = (size.0 as f32, size.1 as f32);
        let scale = (w / MENU.0 as f32).min(h / MENU.1 as f32);
        let gap = |full: f32, menu: u32| ((full - menu as f32 * scale) / 2.0).floor().max(0.0);
        Self {
            scale: (scale, scale),
            offset: (gap(w, MENU.0), gap(h, MENU.1)),
        }
    }

    /// Stretched over the whole screen, as the game does.
    pub fn stretched(size: (u32, u32)) -> Self {
        Self {
            scale: (size.0 as f32 / MENU.0 as f32, size.1 as f32 / MENU.1 as f32),
            offset: (0.0, 0.0),
        }
    }

    /// The parts of the screen the menus leave free, as `[x0, y0, x1, y1]`.
    pub fn bars(&self, size: (u32, u32)) -> [Option<[u32; 4]>; 2] {
        let (w, h) = size;
        let (x, y) = (self.offset.0 as u32, self.offset.1 as u32);
        let right = ((self.offset.0 + MENU.0 as f32 * self.scale.0).ceil() as u32).min(w);
        let bottom = ((self.offset.1 + MENU.1 as f32 * self.scale.1).ceil() as u32).min(h);
        if x > 0 {
            [Some([0, 0, x, h]), (right < w).then_some([right, 0, w, h])]
        } else if y > 0 {
            [
                Some([0, 0, w, y]),
                (bottom < h).then_some([0, bottom, w, h]),
            ]
        } else {
            [None, None]
        }
    }
}

/// Where the line from `origin` along `direction` is at `height`.
/// `None` if it never gets there.
pub fn ground_at(origin: [f32; 3], direction: [f32; 3], height: f32) -> Option<(f32, f32)> {
    if direction[2].abs() < 1e-6 {
        return None;
    }
    let t = (height - origin[2]) / direction[2];
    let at = (origin[0] + direction[0] * t, origin[1] + direction[1] * t);
    (at.0.is_finite() && at.1.is_finite()).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_gets_the_windows_shape() {
        assert_eq!(game_size((1920, 1080), 720), (1280, 720));
        assert_eq!(game_size((3840, 2160), 600), (1066, 600));
        assert_eq!(game_size((1024, 768), 768), (1024, 768));
    }

    #[test]
    fn it_never_asks_for_more_than_the_game_can_draw() {
        assert_eq!(game_size((3440, 1440), 1200), (1600, 670));
        for window in [(1728, 1117), (5120, 1440), (800, 600), (600, 1000), (1, 1)] {
            for height in [600, 720, 900, 1200] {
                let (w, h) = game_size(window, height);
                assert!(w <= LARGEST.0 && h <= LARGEST.1, "{window:?} {height}");
                assert!(w >= MENU.0 && h >= MENU.1, "{window:?} {height}");
            }
        }
    }

    #[test]
    fn a_window_fits_its_screen() {
        assert_eq!(window_size((1920, 1080)), (1728, 972));
        let (w, h) = window_size((1024, 768));
        assert!(w <= 1024 && h <= 768);
    }

    #[test]
    fn a_window_that_is_too_large_keeps_its_shape() {
        assert_eq!(fit((1600, 900), (1920, 1000)), (1600, 900));
        assert_eq!(fit((1600, 900), (1000, 740)), (1000, 562));
        assert_eq!(fit((1600, 900), (1600, 450)), (800, 450));
    }

    #[test]
    fn menus_are_centred_and_not_stretched() {
        let place = MenuPlace::centred((1280, 720));
        assert_eq!(place.scale, (1.5, 1.5));
        assert_eq!(place.offset, (160.0, 0.0));
        assert_eq!(
            place.bars((1280, 720)),
            [Some([0, 0, 160, 720]), Some([1120, 0, 1280, 720])]
        );
        assert_eq!(MenuPlace::centred((1024, 768)).bars((1024, 768)), [None; 2]);
        let tall = MenuPlace::centred((1280, 1024));
        assert_eq!(tall.offset, (0.0, 32.0));
        assert_eq!(tall.bars((1280, 1024))[1], Some([0, 992, 1280, 1024]));
    }

    #[test]
    fn finds_the_ground_under_a_point() {
        let at = ground_at([10.0, 20.0, 100.0], [0.5, -1.0, 1.0], 0.0);
        assert_eq!(at, Some((-40.0, 120.0)));
        assert_eq!(ground_at([0.0; 3], [1.0, 0.0, 0.0], 5.0), None);
    }
}
