//! Reading 32-bit Windows programs, loaded or as files.

/// Identifies one build of a program by its header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Build {
    pub timestamp: u32,
    pub image_size: u32,
}

/// The one version on GOG and Steam.
pub const GAME: Build = Build {
    timestamp: 0x38f2_53ba,
    image_size: 0x17_c000,
};
pub const RENDERER: Build = Build {
    timestamp: 0x38ed_5e85,
    image_size: 0xd_0000,
};

pub fn u32_at(image: &[u8], offset: usize) -> Option<u32> {
    let bytes = image.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn nt_headers(image: &[u8]) -> Option<usize> {
    let offset = u32_at(image, 0x3c)? as usize;
    (image.get(..2)? == b"MZ" && u32_at(image, offset)? == 0x4550).then_some(offset)
}

pub fn build_of(image: &[u8]) -> Option<Build> {
    let nt = nt_headers(image)?;
    Some(Build {
        timestamp: u32_at(image, nt + 8)?,
        image_size: u32_at(image, nt + 24 + 56)?,
    })
}

/// Offsets of the import slots of a loaded program that hold `target`.
pub fn import_slots(image: &[u8], target: u32) -> Vec<usize> {
    let mut found = Vec::new();
    let Some(mut descriptor) = nt_headers(image)
        .and_then(|nt| u32_at(image, nt + 24 + 104))
        .filter(|&rva| rva != 0)
        .map(|rva| rva as usize)
    else {
        return found;
    };
    // Name and FirstThunk are both zero in the terminating descriptor.
    while let (Some(name), Some(thunks)) = (
        u32_at(image, descriptor + 12),
        u32_at(image, descriptor + 16),
    ) {
        if name == 0 || thunks == 0 {
            break;
        }
        let mut slot = thunks as usize;
        while let Some(value) = u32_at(image, slot).filter(|&value| value != 0) {
            if value == target {
                found.push(slot);
            }
            slot += 4;
        }
        descriptor += 20;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image() -> Vec<u8> {
        let mut image = vec![0u8; 0x400];
        let mut put = |at: usize, value: u32| {
            image[at..at + 4].copy_from_slice(&value.to_le_bytes());
        };
        put(0, 0x5a4d);
        put(0x3c, 0x80);
        put(0x80, 0x4550);
        put(0x88, GAME.timestamp);
        put(0x80 + 24 + 56, GAME.image_size);
        put(0x80 + 24 + 104, 0x200);
        for (descriptor, name, thunks) in [(0x200, 0x300, 0x340), (0x214, 0x310, 0x360)] {
            put(descriptor + 12, name);
            put(descriptor + 16, thunks);
        }
        put(0x340, 0x1111);
        put(0x344, 0x2222);
        put(0x360, 0x3333);
        put(0x364, 0x2222);
        image
    }

    #[test]
    fn recognises_a_build() {
        assert_eq!(build_of(&image()), Some(GAME));
        assert_eq!(build_of(b"MZ"), None);
        assert_eq!(build_of(&[0; 64]), None);
    }

    #[test]
    fn finds_import_slots_in_every_library() {
        assert_eq!(import_slots(&image(), 0x2222), [0x344, 0x364]);
        assert!(import_slots(&image(), 0x4444).is_empty());
        assert!(import_slots(&image()[..0x100], 0x2222).is_empty());
    }
}
