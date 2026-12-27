//! Bytes that are not text, inside JSON: base64 as in RFC 4648 §4, with its
//! padding. Reading accepts only what writing gives.

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `bytes` as base64.
#[must_use]
pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let bits = group
            .iter()
            .fold(0u32, |bits, b| (bits << 8) + u32::from(*b))
            << (8 * (3 - group.len()));
        for place in 0..4 {
            out.push(match place <= group.len() {
                true => char::from(DIGITS[(bits >> (18 - 6 * place)) as usize & 63]),
                false => '=',
            });
        }
    }
    out
}

/// The bytes `encode` made `text` from, or nothing if it made no such text.
#[must_use]
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let mut value = [None; 256];
    for (n, digit) in (0u32..).zip(DIGITS) {
        value[usize::from(*digit)] = Some(n);
    }
    let (groups, []) = text.as_bytes().as_chunks::<4>() else {
        return None;
    };
    let mut out = Vec::with_capacity(groups.len() * 3);
    for (i, group) in groups.iter().enumerate() {
        let padding = match group {
            [_, _, b'=', b'='] => 2,
            [_, _, _, b'='] => 1,
            _ => 0,
        };
        // only the end is padded
        if padding > 0 && i + 1 < groups.len() {
            return None;
        }
        let mut bits = 0;
        for digit in &group[..4 - padding] {
            bits = (bits << 6) + value[usize::from(*digit)]?;
        }
        bits <<= 6 * padding;
        let bytes = bits.to_be_bytes();
        let (kept, rest) = bytes[1..].split_at(3 - padding);
        // bits that stand for nothing are none
        if rest.iter().any(|b| *b != 0) {
            return None;
        }
        out.extend_from_slice(kept);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The examples of RFC 4648 §10, and the digits at both ends.
    #[test]
    fn it_is_the_standard_one() {
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
            (&[0, 0, 0], "AAAA"),
            (&[255, 255, 255], "////"),
            (&[251, 239, 190], "++++"),
        ] {
            assert_eq!(encode(bytes), text);
            assert_eq!(decode(text).as_deref(), Some(bytes), "{text}");
        }
    }

    #[test]
    fn every_byte_comes_back_at_every_place() {
        let all: Vec<u8> = (0..=255).chain((0..=255).rev()).collect();
        for from in 0..4 {
            for to in all.len() - 4..=all.len() {
                let bytes = &all[from..to];
                assert_eq!(decode(&encode(bytes)).as_deref(), Some(bytes));
            }
        }
    }

    #[test]
    fn what_was_never_written_is_not_read() {
        for text in [
            "Zg", "Zg=", "Zg==\n", "Zg== ", "Z===", "====", "Zg==Zg==", "Zm8=Zm9v", "Zh==", "Zm9=",
            "Zm-_", "Zm\u{e9}", "=g==", "Zm=v", "Z\u{0}9v",
        ] {
            assert_eq!(decode(text), None, "{text:?}");
        }
    }
}
