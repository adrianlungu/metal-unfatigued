# Metal Unfatigued

A mod that brings **Metal Fatigue** (2000) to today's screens, and fixes a few things on the way.

**[Download Setup](https://github.com/adrianlungu/metal-unfatigued/releases/latest/download/Metal-Unfatigued-Setup.exe)** · [All versions](https://github.com/adrianlungu/metal-unfatigued/releases)

## What you get

- **Widescreen** in any size, with undistorted menus and sharper text
- **A smoother picture**, drawn by [GlideVK](https://github.com/adrianlungu/GlideVK) (included)
- **New ground textures** for the brown planet: tick them in Setup (still being tested)
- **A real window:** move it, and the game goes on while you use another program
- **More overview:** zoom out further, move the map with the middle mouse button
- **Better multiplayer:** works with a VPN on, lists the games of people you know, copes with bad connections
- **No more invisible units** on Apple silicon
- **Updates itself**

The game's own files are never changed.

## Install

1. Get the **GOG or Steam** version of the game.
2. Run **Setup** where the game is installed. On a Mac with Rum, run it in the game's bottle.
3. In the game, keep **Glide** as the driver, and any resolution except 640x480.

Run Setup again to change settings or remove the mod.

> Tested on Apple silicon Macs. It should work on Windows, but nobody has tried yet.

## Multiplayer

- **Everyone needs the same version** of the mod.
- **First time with someone?** Enter their IP address under "Players' IPs" in Setup. After that, their games show up by themselves.
- **Over the internet** (not tested yet): use the same VPN, or open TCP and UDP ports 2300-2400 and 47624 on both routers.

## Settings

Setup has the common ones. The rest are in `metal-unfatigued.ini`, next to the game:

| Setting | What it does |
| --- | --- |
| `smooth_picture = no` | Shows the raw, unsmoothed look |
| `interface_height` | 600 to 1200; smaller makes the toolbar and text larger |
| `zoom_out` | 100 to 200 percent of the original |
| `auto_update = no` | Stops automatic updates |

## Something wrong?

[Open an issue](https://github.com/adrianlungu/metal-unfatigued/issues) and attach these files from the game's folder:

- **It looks wrong:** press **Ctrl+Shift+B** in the battle, then attach `metal-unfatigued-report-1.txt` and `.bmp`
- **It crashed:** `metal-unfatigued-crash.txt`
- **Always:** `metal-unfatigued.log`

Nothing is sent by itself.

<details>
<summary><b>Building it yourself</b></summary>

Needs Rust with the `i686-pc-windows-gnu` target, and MinGW-w64.

    scripts/build.sh      # dist/Metal-Unfatigued-Setup.exe
    cargo test            # everything that needs no game

- `crates/core`: settings, screen layout, painting the ground, installing. Tested without the game.
- `crates/mod`: the `glide2x.dll` the game loads. It adjusts the running game and passes drawing on to GlideVK.
- `crates/mod/ground.bin`: the ground materials, made with an image generator (Z-Image Turbo) from descriptions only.
- `crates/setup`: the setup program, with the mod and GlideVK inside.

</details>

## License

MIT or Apache-2.0, at your choice. Metal Fatigue belongs to its owners; you need your own copy.
