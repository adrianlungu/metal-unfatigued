//! Which version is installed, and which one is the latest on GitHub.
use sha2::{Digest, Sha256};

/// In both the mod and Setup, so that a file tells its version.
pub const NAME_AND_VERSION: &str = concat!("Metal Unfatigued ", env!("CARGO_PKG_VERSION"));
const NAME: &[u8] = b"Metal Unfatigued ";

/// The files of a release. `scripts/build.sh` makes both.
pub const SETUP: &str = "Metal-Unfatigued-Setup.exe";
pub const LATEST: &str = "latest.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub [u32; 3]);

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let mut numbers = text.split('.').map(|number| number.parse().ok());
        let version = [numbers.next()??, numbers.next()??, numbers.next()??];
        numbers.next().is_none().then_some(Self(version))
    }

    /// The version of this program.
    pub fn own() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Self([0; 3]))
    }

    /// The version of a file of the mod.
    pub fn of(file: &[u8]) -> Option<Self> {
        let starts = file.windows(NAME.len()).enumerate();
        starts
            .filter(|(_, bytes)| *bytes == NAME)
            .find_map(|(at, _)| {
                let rest = &file[at + NAME.len()..];
                let end = rest
                    .iter()
                    .position(|c| !c.is_ascii_digit() && *c != b'.')
                    .unwrap_or(rest.len());
                Self::parse(std::str::from_utf8(&rest[..end]).ok()?)
            })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

/// `latest.txt`: the version, and the SHA-256 of its Setup.
#[derive(Debug, PartialEq, Eq)]
pub struct Latest {
    pub version: Version,
    sha256: String,
}

impl Latest {
    pub fn parse(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let version = Version::parse(words.next()?)?;
        let sha256 = words.next()?.to_ascii_lowercase();
        let is_hash = sha256.len() == 64 && sha256.bytes().all(|c| c.is_ascii_hexdigit());
        is_hash.then_some(Self { version, sha256 })
    }

    /// Whether this is the Setup that was released.
    pub fn is(&self, setup: &[u8]) -> bool {
        let hash = Sha256::digest(setup);
        let hash: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
        hash == self.sha256
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        let version = |text| Version::parse(text).unwrap();
        assert!(version("0.10.0") > version("0.9.9"));
        assert!(version("1.0.0") > version("0.10.0"));
        assert_eq!(version("0.2.1").to_string(), "0.2.1");
        for text in ["", "1.2", "1.2.3.4", "1.2.x", "v1.2.3", "1.2.3-beta"] {
            assert_eq!(Version::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_file_tells_its_version() {
        let file = b"\0Metal Unfatigued Setup again\0Metal Unfatigued 0.12.3\r\ncode";
        assert_eq!(Version::of(file), Some(Version([0, 12, 3])));
        assert_eq!(
            Version::of(NAME_AND_VERSION.as_bytes()),
            Some(Version::own())
        );
        assert_eq!(Version::of(b"nGlide"), None);
    }

    #[test]
    fn only_the_released_setup_is_accepted() {
        let hash = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        let latest = Latest::parse(&format!("0.3.0 {hash}\n")).unwrap();
        assert_eq!(latest.version, Version([0, 3, 0]));
        assert!(latest.is(b"abc"));
        assert!(!latest.is(b"abd"));
        for text in ["", "0.3.0", "0.3.0 123", "<html> not found"] {
            assert_eq!(Latest::parse(text), None, "{text}");
        }
    }
}
