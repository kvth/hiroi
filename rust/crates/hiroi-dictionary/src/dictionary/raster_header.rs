//! Pictures' sizes from their headers, for a [`super::dictionary_db::DictionaryDb`] off the phone.

/// A PNG's, JPEG's, GIF's, WebP's, BMP's or AVIF's (or HEIF's) width and height, from its header, as
/// Android's BitmapFactory tells them in the app (None for what it can't decode, such as SVG): for
/// importing dictionaries off the phone (examples/import_dictionaries.rs, the tests).
pub fn size(b: &[u8]) -> Option<(i32, i32)> {
    let u8_at = |i: usize| b.get(i).map(|&x| i32::from(x));
    let be16 = |i: usize| Some((u8_at(i)? << 8) | u8_at(i + 1)?);
    let le16 = |i: usize| Some(u8_at(i)? | (u8_at(i + 1)? << 8));
    let be32 = |i: usize| Some((be16(i)? << 16) | be16(i + 2)?);
    let le32 = |i: usize| Some(le16(i)? | (le16(i + 2)? << 16));
    let ascii = |i: usize, s: &str| b.get(i..i + s.len()) == Some(s.as_bytes());
    if ascii(1, "PNG") && ascii(12, "IHDR") {
        Some((be32(16)?, be32(20)?))
    } else if ascii(0, "GIF8") {
        Some((le16(6)?, le16(8)?))
    } else if ascii(0, "BM") {
        Some((le32(18)?, le32(22)?.abs()))
    } else if ascii(0, "RIFF") && ascii(8, "WEBP") {
        if ascii(12, "VP8 ") {
            Some((le16(26)? & 0x3fff, le16(28)? & 0x3fff))
        } else if ascii(12, "VP8L") {
            let bits = le32(21)?;
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
        } else if ascii(12, "VP8X") {
            Some((
                1 + u8_at(24)? + (u8_at(25)? << 8) + (u8_at(26)? << 16),
                1 + u8_at(27)? + (u8_at(28)? << 8) + (u8_at(29)? << 16),
            ))
        } else {
            None
        }
    } else if u8_at(0)? == 0xff && u8_at(1)? == 0xd8 {
        let mut i = 2;
        while i + 9 < b.len() {
            if u8_at(i)? != 0xff {
                return None;
            }
            let marker = u8_at(i + 1)?;
            if marker == 0xff {
                i += 1;
                continue;
            }
            if (0xc0..=0xcf).contains(&marker) && marker != 0xc4 && marker != 0xc8 && marker != 0xcc {
                return Some((be16(i + 7)?, be16(i + 5)?));
            }
            i += 2 + be16(i + 2)? as usize;
        }
        None
    } else if ascii(4, "ftyp") {
        let find = |s: &str| b.windows(s.len()).position(|w| w == s.as_bytes());
        let ispe = find("ispe").filter(|&i| i >= 4)?;
        let (w, h) = (be32(ispe + 8)?, be32(ispe + 12)?);
        match find("irot") {
            Some(irot) if irot >= 4 && u8_at(irot + 4)? & 1 == 1 => Some((h, w)),
            _ => Some((w, h)),
        }
    } else {
        None
    }
}
