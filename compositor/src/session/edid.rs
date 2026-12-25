//! The make, model and serial number of a screen, read from its EDID block. Only the reading is here: `drm` gets the
//! bytes from the card.

/// `Make Model Serial`, as it is written in `[screens."..."]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ident {
    pub make: String,
    pub model: String,
    pub serial: String,
}

impl Ident {
    pub fn text(&self) -> String {
        format!("{} {} {}", self.make, self.model, self.serial)
    }
}

const HEADER: [u8; 8] = [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0];
/// Where the four 18-byte descriptors begin.
const DESCRIPTORS: [usize; 4] = [54, 72, 90, 108];
const NAME: u8 = 0xFC;
const SERIAL: u8 = 0xFF;

/// The identity in an EDID block of at least 128 bytes; `None` when the bytes are not one. The make is the three
/// letters of the manufacturer code. The model is the name the screen gives, else its product code in hex. The serial
/// is the serial text the screen gives, else its number in decimal.
pub fn parse(edid: &[u8]) -> Option<Ident> {
    if edid.len() < 128 || edid[..8] != HEADER {
        return None;
    }
    let code = u16::from_be_bytes([edid[8], edid[9]]);
    let letter = |shift: u16| {
        let n = (code >> shift) & 0x1F;
        (1..=26).contains(&n).then(|| char::from(b'A' + n as u8 - 1))
    };
    let make: String = [letter(10)?, letter(5)?, letter(0)?].iter().collect();
    let product = u16::from_le_bytes([edid[10], edid[11]]);
    let number = u32::from_le_bytes([edid[12], edid[13], edid[14], edid[15]]);
    let (mut name, mut serial) = (None, None);
    for start in DESCRIPTORS {
        let d = &edid[start..start + 18];
        if d[..3] != [0, 0, 0] {
            continue;
        }
        match d[3] {
            NAME => name = name.or_else(|| text(&d[5..18])),
            SERIAL => serial = serial.or_else(|| text(&d[5..18])),
            _ => {}
        }
    }
    Some(Ident { make, model: name.unwrap_or_else(|| format!("{product:04X}")), serial: serial.unwrap_or_else(|| number.to_string()) })
}

/// A descriptor's text: up to the line end, without the spaces it is padded with. Odd bytes are dropped.
fn text(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().position(|&b| b == 0x0A).unwrap_or(bytes.len());
    let s: String = bytes[..end].iter().filter(|b| b.is_ascii_graphic() || **b == b' ').map(|&b| char::from(b)).collect();
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block with the manufacturer code DEL (as Dell screens have), product 0xA0F0 and serial number 0x1234.
    fn block(descriptors: &[(u8, &str)]) -> Vec<u8> {
        let mut b = vec![0u8; 128];
        b[..8].copy_from_slice(&HEADER);
        b[8..10].copy_from_slice(&[0x10, 0xAC]);
        b[10..12].copy_from_slice(&[0xF0, 0xA0]);
        b[12..16].copy_from_slice(&[0x34, 0x12, 0, 0]);
        for (i, (tag, words)) in descriptors.iter().enumerate() {
            let d = &mut b[DESCRIPTORS[i]..DESCRIPTORS[i] + 18];
            d[3] = *tag;
            d[5..18].fill(b' ');
            d[5..5 + words.len()].copy_from_slice(words.as_bytes());
            if words.len() < 13 {
                d[5 + words.len()] = 0x0A;
            }
        }
        b
    }

    #[test]
    fn make_model_and_serial_come_from_the_block() {
        let b = block(&[(NAME, "U2719D"), (SERIAL, "CN0ABC")]);
        assert_eq!(parse(&b), Some(Ident { make: "DEL".into(), model: "U2719D".into(), serial: "CN0ABC".into() }));
        assert_eq!(parse(&b).unwrap().text(), "DEL U2719D CN0ABC");
    }

    #[test]
    fn without_text_the_product_code_and_the_number_are_used() {
        let b = block(&[]);
        assert_eq!(parse(&b), Some(Ident { make: "DEL".into(), model: "A0F0".into(), serial: "4660".into() }));
    }

    #[test]
    fn the_first_name_descriptor_wins_and_empty_text_is_skipped() {
        let b = block(&[(NAME, "   "), (NAME, "Second"), (NAME, "Third")]);
        assert_eq!(parse(&b).unwrap().model, "Second");
    }

    #[test]
    fn bad_bytes_are_refused() {
        assert_eq!(parse(&[0u8; 64]), None);
        let mut b = block(&[]);
        b[1] = 0x20;
        assert_eq!(parse(&b), None);
        let mut b = block(&[]);
        b[8..10].copy_from_slice(&[0, 0]);
        assert_eq!(parse(&b), None);
    }
}
