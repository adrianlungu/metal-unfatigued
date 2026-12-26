//! Where the player's own pointer is, for a game in a window.

/// How far past the edge of the picture the map still scrolls, in pixels.
const REACH: i32 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Picture,
    /// Just past an edge, as when pushing the pointer against it.
    PastEdge,
    /// On the title bar, or farther away: busy with something else.
    Away,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pointer {
    /// In the game's pixels. Outside its screen when the pointer is.
    pub at: [f32; 2],
    pub place: Place,
}

impl Pointer {
    /// `point` and `size` are the pointer and the picture's size in the
    /// window's pixels, both from the picture's corner. `title` is the height
    /// of the title bar above it, and `screen` the size the game believes in.
    pub fn new(point: [i32; 2], size: [i32; 2], title: i32, screen: (u32, u32)) -> Self {
        let past = [0, 1].map(|i| (-point[i]).max(point[i] - size[i] + 1).max(0));
        let on_title = past[0] == 0 && (-title..0).contains(&point[1]);
        let place = if past == [0, 0] {
            Place::Picture
        } else if on_title || past.iter().any(|&past| past > REACH) {
            Place::Away
        } else {
            Place::PastEdge
        };
        let scaled =
            |i: usize, screen: u32| point[i] as f32 * screen as f32 / size[i].max(1) as f32;
        Self {
            at: [scaled(0, screen.0), scaled(1, screen.1)],
            place,
        }
    }
}

/// Leaves out clicks that began outside the picture.
#[derive(Default)]
pub struct Clicks {
    ignored: [bool; 4],
}

impl Clicks {
    pub const fn new() -> Self {
        Self {
            ignored: [false; 4],
        }
    }

    /// `before` and `now` are the buttons as the mouse has them, as a
    /// `DIMOUSESTATE` holds them. Returns them as the game should.
    pub fn filter(&mut self, before: [u8; 4], now: [u8; 4], place: Place) -> [u8; 4] {
        core::array::from_fn(|i| {
            let down = now[i] & 0x80 != 0;
            let pressed = down && before[i] & 0x80 == 0;
            if !down {
                self.ignored[i] = false;
            } else if pressed {
                self.ignored[i] = place != Place::Picture;
            }
            if self.ignored[i] {
                0
            } else {
                now[i]
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32, y: i32) -> Pointer {
        Pointer::new([x, y], [2000, 1000], 30, (1000, 500))
    }

    #[test]
    fn the_arrow_is_where_the_pointer_is() {
        assert_eq!(at(500, 250).at, [250.0, 125.0]);
        assert_eq!(at(500, 250).place, Place::Picture);
        assert_eq!(at(1999, 999).place, Place::Picture);
        assert_eq!(at(0, 0).place, Place::Picture);
    }

    #[test]
    fn edges_scroll_but_the_title_bar_does_not() {
        assert_eq!(at(-1, 500).place, Place::PastEdge);
        assert_eq!(at(2000, 500).place, Place::PastEdge);
        assert_eq!(at(700, 1100).place, Place::PastEdge);
        assert_eq!(at(700, -1).place, Place::Away);
        assert_eq!(at(700, -30).place, Place::Away);
        assert_eq!(at(700, -31).place, Place::PastEdge);
        assert_eq!(at(2500, 500).place, Place::Away);
    }

    #[test]
    fn clicks_outside_are_not_the_games() {
        let (up, down) = ([0; 4], [0x80, 0, 0, 0]);
        let mut clicks = Clicks::new();
        assert_eq!(clicks.filter(up, down, Place::Away), up);
        // Dragged onto the picture: still not.
        assert_eq!(clicks.filter(down, down, Place::Picture), up);
        assert_eq!(clicks.filter(down, up, Place::Picture), up);
        assert_eq!(clicks.filter(up, down, Place::Picture), down);
        // A selection box may leave the picture.
        assert_eq!(clicks.filter(down, down, Place::Away), down);
    }
}
