# Metal Unfatigued

A mod for Metal Fatigue (2000). See README.md for what it does and how to build it.

- Never change the game's files. Patch in memory, after checking the build (`unfatigued_core::pe`) and the bytes
  at each address.
- GlideVK stays a general Glide driver. Anything about this game belongs here.
- Logic that needs no game goes into `crates/core`, with tests.
- Addresses are offsets into the known builds and live in `crates/mod/src/game.rs` or beside their only use, with
  a comment on what is there. `MFatigue.exe` exports 985 C++ names: look there first.

- When the game's options change, it unloads and reloads `GlideRendEng.dll`, often at another address, and calls
  `grSstWinOpen` again. The mod stays loaded (`game::stay_loaded`) and patches each new copy.
- The new ground (`ground.rs` in both crates) may only read the game's map. A new battle can put another map at the
  same address: compare what is drawn with what was read.

## Release

Raise `version` in `Cargo.toml`, commit, and push an annotated tag `vX.Y.Z`. Its message becomes the release's notes.
GitHub builds and publishes it. Before tagging, install the `setup` artifact of the build on `main` and start a
battle with it: GitHub's compiler is not yours, and a version that crashes installs itself everywhere. Every installed copy then updates itself: `latest.txt` of the latest release has the
version and hash, and `crates/setup/src/update.rs` reads it. Never rename the two files of a release. Try an update
before: `UNFATIGUED_RELEASES=http://127.0.0.1:8000/releases scripts/build.sh` makes a Setup that looks there.

## Testing without a display

The real game runs in a throwaway Wine prefix with no screen or sound:

- `HKCU\Software\Wine\Drivers`: `Graphics`=`null`, `Audio`=empty.
- `GLIDEVK_LOG=1 GLIDEVK_CAPTURE=Z:\path\f.ppm GLIDEVK_CAPTURE_FRAME=-30` saves every 30th frame.
- `SendInput` from another program in the prefix moves the game's mouse. Keep steps under 6 pixels, or
  Windows' mouse acceleration changes them.
- Move `TBD/*.avi` away to skip the videos.
- `--features refuse-broadcasts` on `unfatigued-mod` fakes the VPN problem.
- `--features lose-packets` loses every tenth packet of a match; `original-pace` keeps the game's own timing.
- Two players on one Mac: two prefixes, with the Mac's LAN address as `players` in the second. Start and host the
  first one before the other: both want UDP port 47624.
- `--features large-monitor` with `mode=fullscreen` draws at 2560x1440, to judge text.
