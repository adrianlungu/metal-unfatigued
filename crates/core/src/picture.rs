//! Saving a screenshot.

/// A 24-bit BMP of `width` x `height` pixels in RGB565, given from the top.
pub fn bmp(width: u32, height: u32, pixels: &[u16]) -> Vec<u8> {
    const HEADERS: u32 = 54;
    let row = (width * 3).next_multiple_of(4);
    let size = row * height;
    let mut out = Vec::with_capacity((HEADERS + size) as usize);
    out.extend(b"BM");
    for value in [HEADERS + size, 0, HEADERS, 40, width, height] {
        out.extend(value.to_le_bytes());
    }
    out.extend([1, 0, 24, 0]); // planes, bits per pixel
    for value in [0, size, 0, 0, 0, 0] {
        out.extend(value.to_le_bytes());
    }
    for line in pixels.chunks_exact(width as usize).rev() {
        let start = out.len();
        for &p in line {
            let (r, g, b) = (p >> 11, (p >> 5) & 0x3f, p & 0x1f);
            out.extend([
                (b * 255 / 31) as u8,
                (g * 255 / 63) as u8,
                (r * 255 / 31) as u8,
            ]);
        }
        out.resize(start + row as usize, 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bmp_is_stored_from_the_bottom_with_padded_rows() {
        let file = bmp(1, 2, &[0xf800, 0x001f]); // red above blue
        assert_eq!(file.len(), 54 + 2 * 4);
        assert_eq!(&file[..2], b"BM");
        assert_eq!(file[2], file.len() as u8);
        assert_eq!(&file[54..], [255, 0, 0, 0, 0, 0, 255, 0]);
    }
}
