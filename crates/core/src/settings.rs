//! `metal-unfatigued.ini`, next to the game.

use crate::players::{self, Ip};

pub const FILE_NAME: &str = "metal-unfatigued.ini";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// A window if `GLIDEVK_WINDOWED` is set, as with GlideVK alone.
    Auto,
    FullScreen,
    Window,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub widescreen: bool,
    pub mode: Mode,
    /// Size of the window's picture; `None` picks one that fits the screen.
    pub window: Option<(u32, u32)>,
    /// Height of the screen as the game sees it. Smaller makes the toolbar and
    /// everything else larger. The picture is always drawn at full resolution.
    pub interface_height: u32,
    pub sharp_text: bool,
    /// Smooth edges and distant ground, or the pixels as GlideVK draws them.
    pub smooth_picture: bool,
    /// Off: one computer hung at the start of a match with it.
    pub new_ground: bool,
    pub middle_drag: bool,
    /// In percent: 100 keeps the ground under the hand.
    pub drag_speed: u32,
    pub drag_inverted: bool,
    pub edge_scroll: bool,
    /// How far the view can zoom out, in percent of the original game.
    pub zoom_out: u32,
    /// Addresses to look for games at, besides the local network.
    pub players: Vec<Ip>,
    pub network_fix: bool,
    pub crash_report: bool,
    pub auto_update: bool,
    /// Lines of a newer version, kept as they are.
    pub unknown: Vec<String>,
}

/// Below 600 lines the toolbar's lower panels do not fit.
pub const INTERFACE_HEIGHTS: core::ops::RangeInclusive<u32> = 600..=1200;

impl Default for Settings {
    fn default() -> Self {
        Self {
            widescreen: true,
            mode: Mode::Auto,
            window: None,
            interface_height: 720,
            sharp_text: true,
            smooth_picture: true,
            new_ground: false,
            middle_drag: true,
            drag_speed: 100,
            drag_inverted: false,
            edge_scroll: true,
            zoom_out: 150,
            players: Vec::new(),
            network_fix: true,
            crash_report: true,
            auto_update: true,
            unknown: Vec::new(),
        }
    }
}

fn flag(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "yes" | "on" | "true" => Some(true),
        "0" | "no" | "off" | "false" => Some(false),
        _ => None,
    }
}

fn size(value: &str) -> Option<(u32, u32)> {
    let (w, h) = value.split_once(['x', 'X'])?;
    let (w, h) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    ((320..=16384).contains(&w) && (240..=16384).contains(&h)).then_some((w, h))
}

impl Settings {
    /// Values that make no sense keep the default.
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let line = line.trim().trim_start_matches('\u{feff}');
            if line.starts_with([';', '#', '[']) {
                continue;
            }
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            let set = |target: &mut bool| {
                if let Some(value) = flag(value) {
                    *target = value;
                }
            };
            match name.trim().to_ascii_lowercase().as_str() {
                "widescreen" => set(&mut s.widescreen),
                "sharp_text" => set(&mut s.sharp_text),
                "smooth_picture" => set(&mut s.smooth_picture),
                "ground_textures" => set(&mut s.new_ground),
                // 0.2.2 wrote "yes" for everyone, so it does not mean that
                // somebody chose it.
                "new_ground" => {}
                "middle_drag" => set(&mut s.middle_drag),
                "drag_inverted" => set(&mut s.drag_inverted),
                "edge_scroll" => set(&mut s.edge_scroll),
                "network_fix" => set(&mut s.network_fix),
                "crash_report" => set(&mut s.crash_report),
                "auto_update" => set(&mut s.auto_update),
                "mode" => {
                    s.mode = match value.to_ascii_lowercase().as_str() {
                        "fullscreen" => Mode::FullScreen,
                        "window" => Mode::Window,
                        _ => Mode::Auto,
                    }
                }
                "window" => s.window = size(value),
                "players" => s.players = players::parse(value),
                "interface_height" => {
                    if let Ok(value) = value.parse::<u32>() {
                        s.interface_height =
                            value.clamp(*INTERFACE_HEIGHTS.start(), *INTERFACE_HEIGHTS.end());
                    }
                }
                "drag_speed" => {
                    if let Ok(value) = value.parse::<u32>() {
                        s.drag_speed = value.clamp(10, 500);
                    }
                }
                "zoom_out" => {
                    if let Ok(value) = value.parse::<u32>() {
                        s.zoom_out = value.clamp(100, 200);
                    }
                }
                "" => {}
                _ => s.unknown.push(line.into()),
            }
        }
        s
    }

    pub fn to_ini(&self) -> String {
        let yes = |value: bool| if value { "yes" } else { "no" };
        let mode = match self.mode {
            Mode::Auto => "auto",
            Mode::FullScreen => "fullscreen",
            Mode::Window => "window",
        };
        let window = match self.window {
            Some((w, h)) => format!("{w}x{h}"),
            None => "auto".into(),
        };
        let unknown: String = self.unknown.iter().map(|l| format!("{l}\r\n")).collect();
        format!(
            "; Metal Unfatigued. Changes apply the next time the game starts.\r\n\
             \r\n\
             [picture]\r\n\
             widescreen = {}\r\n\
             ; fullscreen, window, or auto (a window if GLIDEVK_WINDOWED is set)\r\n\
             mode = {mode}\r\n\
             ; for example 1600x900, or auto\r\n\
             window = {window}\r\n\
             ; 600 to 1200. Smaller makes the toolbar and text larger.\r\n\
             interface_height = {}\r\n\
             sharp_text = {}\r\n\
             smooth_picture = {}\r\n\
             ; repaints the ground of some planets with new materials\r\n\
             ground_textures = {}\r\n\
             \r\n\
             [camera]\r\n\
             middle_drag = {}\r\n\
             ; percent, 100 keeps the ground under your hand\r\n\
             drag_speed = {}\r\n\
             drag_inverted = {}\r\n\
             edge_scroll = {}\r\n\
             ; 100 to 200 percent of what the game allows\r\n\
             zoom_out = {}\r\n\
             \r\n\
             [multiplayer]\r\n\
             ; IP addresses whose games to list too, separated by commas\r\n\
             players = {}\r\n\
             ; works while a VPN is connected, and remembers who you played with\r\n\
             network_fix = {}\r\n\
             \r\n\
             [fixes]\r\n\
             ; Ctrl+Shift+B in a battle saves a screenshot and a report next to the game\r\n\
             ; writes metal-unfatigued-crash.txt when the game crashes\r\n\
             crash_report = {}\r\n\
             ; looks on GitHub when the game starts, installs when it ends\r\n\
             auto_update = {}\r\n{}",
            yes(self.widescreen),
            self.interface_height,
            yes(self.sharp_text),
            yes(self.smooth_picture),
            yes(self.new_ground),
            yes(self.middle_drag),
            self.drag_speed,
            yes(self.drag_inverted),
            yes(self.edge_scroll),
            self.zoom_out,
            players::list(&self.players, ", "),
            yes(self.network_fix),
            yes(self.crash_report),
            yes(self.auto_update),
            unknown,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_ground_of_0_2_2_does_not_stay_on() {
        let settings = Settings::parse("new_ground = yes\r\n");
        assert!(!settings.new_ground);
        assert!(!settings.to_ini().contains("new_ground"));
        assert!(Settings::parse("ground_textures = yes").new_ground);
    }

    #[test]
    fn survives_a_round_trip() {
        let changed = Settings {
            widescreen: false,
            mode: Mode::Window,
            window: Some((1600, 900)),
            interface_height: 800,
            sharp_text: false,
            smooth_picture: false,
            new_ground: true,
            middle_drag: false,
            drag_speed: 150,
            drag_inverted: true,
            edge_scroll: false,
            zoom_out: 120,
            players: vec![[192, 168, 1, 20], [100, 64, 0, 5]],
            network_fix: false,
            crash_report: false,
            auto_update: false,
            unknown: vec!["later = 1".into()],
        };
        for settings in [Settings::default(), changed] {
            assert_eq!(Settings::parse(&settings.to_ini()), settings);
        }
    }

    #[test]
    fn nonsense_keeps_the_defaults() {
        let text = "mode=sideways\nwindow=12\ninterface_height=tall\nmiddle_drag=perhaps\n=\nx";
        assert_eq!(Settings::parse(text), Settings::default());
    }

    #[test]
    fn values_out_of_range_are_limited() {
        let s = Settings::parse("interface_height=100\ndrag_speed=9999");
        assert_eq!((s.interface_height, s.drag_speed), (600, 500));
        assert_eq!(Settings::parse("window=99999x1").window, None);
    }
}
