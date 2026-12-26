//! Putting the mod into a game folder and taking it out again.
use crate::pe::{self, Build};
use crate::players;
use crate::release::{self, Version};
use crate::settings::{self, Settings};
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::Path;

/// The mod, under the name the game loads.
const MOD: &str = "glide2x.dll";
const GLIDEVK: &str = "glidevk.dll";
/// What was called `glide2x.dll` before.
const BACKUP: &str = "glide2x.dll.original";
const LOG: &str = "metal-unfatigued.log";
/// A newer Setup, while it waits for the game to end.
pub const UPDATE: &str = "metal-unfatigued-update.exe";
pub const UPDATE_LOG: &str = "metal-unfatigued-update.log";
/// Only the mod's DLL contains this: it is part of one of its messages.
const MARK: &[u8] = b"Run Metal Unfatigued Setup again";

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    NoGame,
    OtherVersion(&'static str),
    InUse,
    File(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoGame => write!(f, "Metal Fatigue is not in this folder."),
            Self::OtherVersion(file) => write!(
                f,
                "{file} is another version. Only the one from GOG and Steam is supported."
            ),
            Self::InUse => write!(f, "Close Metal Fatigue first."),
            Self::File(problem) => write!(f, "{problem}"),
        }
    }
}

fn file_error(name: &str, error: &std::io::Error) -> Error {
    // 32: open in another program. 1224: loaded by one.
    if matches!(error.raw_os_error(), Some(32 | 1224)) && cfg!(windows) {
        Error::InUse
    } else {
        Error::File(format!("{name}: {error}"))
    }
}

fn check(folder: &Path, name: &'static str, build: Build) -> Result<(), Error> {
    let mut header = Vec::new();
    let file = fs::File::open(folder.join(name)).map_err(|_| Error::NoGame)?;
    file.take(0x1000)
        .read_to_end(&mut header)
        .map_err(|error| file_error(name, &error))?;
    match pe::build_of(&header) {
        Some(found) if found == build => Ok(()),
        _ => Err(Error::OtherVersion(name)),
    }
}

/// Whether the folder has the version of the game that the mod knows.
pub fn check_game(folder: &Path) -> Result<(), Error> {
    check(folder, "MFatigue.exe", pe::GAME)?;
    check(folder, "GlideRendEng.dll", pe::RENDERER)
}

pub fn is_installed(folder: &Path) -> bool {
    fs::read(folder.join(MOD)).is_ok_and(|file| file.windows(MARK.len()).any(|bytes| bytes == MARK))
}

pub fn installed_version(folder: &Path) -> Option<Version> {
    Version::of(&fs::read(folder.join(MOD)).ok()?)
}

pub fn settings(folder: &Path) -> Settings {
    let text = fs::read(folder.join(settings::FILE_NAME)).unwrap_or_default();
    Settings::parse(&String::from_utf8_lossy(&text))
}

fn rename(folder: &Path, from: &str, to: &str) -> Result<(), Error> {
    fs::rename(folder.join(from), folder.join(to)).map_err(|error| file_error(from, &error))
}

/// Leave the file alone if it is the same, so that settings can be saved while
/// the game runs. Otherwise write next to it first, so that a full disk cannot leave half a file.
fn write(folder: &Path, name: &str, contents: &[u8]) -> Result<(), Error> {
    if fs::read(folder.join(name)).is_ok_and(|now| now == contents) {
        return Ok(());
    }
    let temporary = format!("{name}.new");
    fs::write(folder.join(&temporary), contents).map_err(|error| file_error(name, &error))?;
    fs::rename(folder.join(&temporary), folder.join(name)).map_err(|error| {
        let _ = fs::remove_file(folder.join(&temporary));
        // 5: access denied. The folder can be written to, so the file is in use.
        match error.raw_os_error() {
            Some(5) if cfg!(windows) => Error::InUse,
            _ => file_error(name, &error),
        }
    })
}

fn delete(folder: &Path, name: &str) -> Result<(), Error> {
    match fs::remove_file(folder.join(name)) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(file_error(name, &error)),
        _ => Ok(()),
    }
}

pub struct Files<'a> {
    pub the_mod: &'a [u8],
    pub glidevk: &'a [u8],
    /// Stays with the game, to change settings and to look for updates.
    pub setup: &'a [u8],
}

/// Install or update the mod, or only change its settings. The first file to
/// change is the one a running game has open, so that fails before any other.
pub fn install(folder: &Path, files: &Files, settings: &Settings) -> Result<(), Error> {
    check_game(folder)?;
    if folder.join(MOD).exists() && !is_installed(folder) {
        // Also after someone has put another glide2x.dll over the mod.
        rename(folder, MOD, BACKUP)?;
    }
    if installed_version(folder) > Some(Version::own()) {
        // An older Setup, still around after an update.
        return write(folder, settings::FILE_NAME, settings.to_ini().as_bytes());
    }
    write(folder, MOD, files.the_mod)
        .and_then(|()| write(folder, GLIDEVK, files.glidevk))
        .and_then(|()| write(folder, release::SETUP, files.setup))
        .and_then(|()| write(folder, settings::FILE_NAME, settings.to_ini().as_bytes()))
        .inspect_err(|_| {
            // Without its companion the mod would keep the game from starting.
            if !folder.join(GLIDEVK).exists() {
                let _ = remove(folder);
            }
        })
}

/// Put everything back as it was before the first [`install`].
pub fn remove(folder: &Path) -> Result<(), Error> {
    if is_installed(folder) {
        delete(folder, MOD)?;
    }
    if folder.join(BACKUP).exists() {
        if folder.join(MOD).exists() {
            // Someone has replaced the mod by hand: theirs stays.
            delete(folder, BACKUP)?;
        } else {
            rename(folder, BACKUP, MOD)?;
        }
    }
    for name in [
        GLIDEVK,
        settings::FILE_NAME,
        players::FILE_NAME,
        LOG,
        UPDATE_LOG,
    ] {
        delete(folder, name)?;
    }
    for name in [UPDATE, release::SETUP] {
        // Fails for the one that is running this, which then stays.
        let _ = delete(folder, name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("unfatigued-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            let folder = Self(path);
            folder.program("MFatigue.exe", pe::GAME);
            folder.program("GlideRendEng.dll", pe::RENDERER);
            folder
        }

        fn program(&self, name: &str, build: Build) {
            let mut file = vec![0u8; 0x400];
            let mut put = |at: usize, value: u32| {
                file[at..at + 4].copy_from_slice(&value.to_le_bytes());
            };
            put(0, 0x5a4d);
            put(0x3c, 0x80);
            put(0x80, 0x4550);
            put(0x88, build.timestamp);
            put(0x80 + 24 + 56, build.image_size);
            fs::write(self.0.join(name), file).unwrap();
        }

        fn text(&self, name: &str) -> Option<String> {
            fs::read_to_string(self.0.join(name)).ok()
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn the_mod(version: &str) -> Vec<u8> {
        [b"Metal Unfatigued ", version.as_bytes(), b"\0", MARK].concat()
    }

    fn files(the_mod: &[u8]) -> Files<'_> {
        Files {
            the_mod,
            glidevk: b"vk",
            setup: b"setup",
        }
    }

    fn put(folder: &Folder, version: &str) {
        install(&folder.0, &files(&the_mod(version)), &Settings::default()).unwrap();
    }

    #[test]
    fn removing_restores_the_folder() {
        let folder = Folder::new("restore");
        fs::write(folder.0.join(MOD), "nGlide").unwrap();
        let before = folder.names();
        put(&folder, "0.1.0");
        assert!(is_installed(&folder.0));
        assert_eq!(folder.text(BACKUP).as_deref(), Some("nGlide"));
        put(&folder, "0.2.0");
        assert_eq!(folder.text(BACKUP).as_deref(), Some("nGlide"));
        remove(&folder.0).unwrap();
        assert_eq!(folder.text(MOD).as_deref(), Some("nGlide"));
        assert_eq!(folder.names(), before);
        remove(&folder.0).unwrap();
        assert_eq!(folder.names(), before);
    }

    #[test]
    fn works_without_a_glide_of_its_own() {
        let folder = Folder::new("none");
        let before = folder.names();
        put(&folder, "0.1.0");
        remove(&folder.0).unwrap();
        assert_eq!(folder.names(), before);
    }

    #[test]
    fn keeps_a_glide_that_replaced_the_mod() {
        let folder = Folder::new("replaced");
        fs::write(folder.0.join(MOD), "old").unwrap();
        put(&folder, "0.1.0");
        fs::write(folder.0.join(MOD), "newer").unwrap();
        assert!(!is_installed(&folder.0));
        put(&folder, "0.2.0");
        assert_eq!(folder.text(BACKUP).as_deref(), Some("newer"));
        fs::write(folder.0.join(MOD), "newest").unwrap();
        remove(&folder.0).unwrap();
        assert_eq!(folder.text(MOD).as_deref(), Some("newest"));
        assert_eq!(folder.text(BACKUP), None);
    }

    #[test]
    fn settings_are_kept_where_the_game_finds_them() {
        let folder = Folder::new("settings");
        let changed = Settings {
            interface_height: 900,
            ..Settings::default()
        };
        install(&folder.0, &files(&the_mod("0.1.0")), &changed).unwrap();
        assert_eq!(settings(&folder.0), changed);
    }

    #[test]
    fn an_older_setup_only_changes_settings() {
        let folder = Folder::new("older");
        put(&folder, "0.1.0");
        let newer = the_mod("99.0.0");
        fs::write(folder.0.join(MOD), &newer).unwrap();
        fs::write(folder.0.join(settings::FILE_NAME), "later = 1\r\n").unwrap();
        let changed = Settings {
            edge_scroll: false,
            ..settings(&folder.0)
        };
        install(&folder.0, &files(&the_mod("0.2.0")), &changed).unwrap();
        assert_eq!(fs::read(folder.0.join(MOD)).unwrap(), newer);
        assert_eq!(settings(&folder.0), changed);
        assert_eq!(changed.unknown, ["later = 1"]);
    }

    #[test]
    fn refuses_other_folders_and_versions() {
        let folder = Folder::new("other");
        let other = Build {
            timestamp: 1,
            ..pe::GAME
        };
        folder.program("MFatigue.exe", other);
        let before = folder.names();
        let result = install(&folder.0, &files(&the_mod("0.1.0")), &Settings::default());
        assert_eq!(result, Err(Error::OtherVersion("MFatigue.exe")));
        assert_eq!(folder.names(), before);
        assert_eq!(check_game(&std::env::temp_dir()), Err(Error::NoGame));
    }
}
