# Metal Unfatigued

Metal Fatigue (2000) on today's screens: widescreen, menus in their right shape, zooming out further, moving
the map with the middle mouse button, sharper text, and multiplayer that works while a VPN is connected, lists the
games of people you know and recovers faster from a bad connection. Units no longer turn invisible on Apple
silicon. It comes with [GlideVK](https://github.com/adrianlungu/GlideVK), which does the drawing.

It works with the version of the game on GOG and Steam, and changes none of the game's own files. So far it has
only been tested under Wine on an Apple silicon Mac; it is meant to work on Windows too.

## Install

Run [Metal-Unfatigued-Setup.exe](https://github.com/adrianlungu/metal-unfatigued/releases/latest/download/Metal-Unfatigued-Setup.exe)
where the game is installed: on a Mac with Rum, in the game's bottle. The same program changes the settings and
removes everything again.

A copy of it stays in the game's folder. Whenever the game starts, that copy looks on GitHub for a new version, and
installs it after the game has ended. "Update automatically" in Setup turns this off.

In the game, keep Glide as the driver, and any resolution except 640x480.

Everyone in a multiplayer game should use the same version.

## Settings

Setup has the common ones. All of them are in `metal-unfatigued.ini`, next to the game.

`interface_height` decides how large the toolbar and text are, not how sharp the game is. The game believes its
screen is that many lines high; the picture is always drawn at the full size of the window or screen.

## Multiplayer

Games of people you have played with show up in the list by themselves, also outside your own network. To see
someone's games before that, enter their IP address once under "Players' IPs" in Setup. Remembered addresses are in
`metal-unfatigued-players.txt`. Over the internet, both
players' routers have to let the game through (TCP and UDP 2300-2400 and 47624), or both use the same VPN. That has
not been tested yet.

## When something goes wrong

- `metal-unfatigued.log` says what the mod did, and `metal-unfatigued-update.log` what became of an update.
- `metal-unfatigued-crash.txt` says where the game crashed. Please attach it and the log to an issue.
- If something looks wrong in a battle, press Ctrl+Shift+B. A white border flashes, and
  `metal-unfatigued-report-1.txt` and `.bmp` have the state of every unit and a screenshot. Nothing is sent.

## Build

    scripts/build.sh      # dist/Metal-Unfatigued-Setup.exe
    cargo test            # everything that needs no game

Needs Rust with the `i686-pc-windows-gnu` target, and MinGW-w64.

- `crates/core`: settings, screen layout, installing. Runs and is tested anywhere.
- `crates/mod`: the `glide2x.dll` the game loads. It adjusts the running game and passes drawing on to GlideVK.
- `crates/setup`: the setup program, with the mod and GlideVK inside.

## License

MIT or Apache-2.0, at your choice. Metal Fatigue belongs to its owners; you need your own copy.
