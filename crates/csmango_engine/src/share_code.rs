//! A match's share code, `CSGO-xxxxx-xxxxx-xxxxx-xxxxx-xxxxx`: Valve's way
//! of naming one matchmaking match to someone else. It holds the three
//! numbers the game coordinator asks for to say where the match's demo is.

/// The 57 letters a share code is written in, lowest digit first. Letters
/// that read alike (I, l, 0, 1 and g) are left out.
const SHARE_CODE_LETTERS: &[u8; 57] = b"ABCDEFGHJKLMNOPQRSTUVWXYZabcdefhijkmnopqrstuvwxyz23456789";
const SHARE_CODE_PREFIX: &str = "CSGO";
const SHARE_CODE_LETTER_COUNT: usize = 25;
const SHARE_CODE_GROUP: usize = 5;
/// The number a code spells: the match's id, the outcome's and the token,
/// eight, eight and two bytes, each lowest byte first.
const SHARE_CODE_BYTES: usize = 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MatchCode {
    pub match_id: u64,
    pub outcome_id: u64,
    pub token: u32,
}

/// The numbers a share code holds, or `None` for text that is not one.
/// Dashes may be left out, as when a code is typed by hand.
pub fn match_code(text: &str) -> Option<MatchCode> {
    let letters = text
        .trim()
        .strip_prefix(SHARE_CODE_PREFIX)?
        .replace('-', "");
    if letters.len() != SHARE_CODE_LETTER_COUNT {
        return None;
    }
    let bytes = number_spelled(letters.as_bytes())?;
    Some(MatchCode {
        match_id: u64_lowest_first(&bytes[0..8]),
        outcome_id: u64_lowest_first(&bytes[8..16]),
        token: u32::from(bytes[16]) | (u32::from(bytes[17]) << 8),
    })
}

/// A share code written the one way Valve writes it, so that two spellings
/// of one code compare equal.
pub fn share_code_text(text: &str) -> Option<String> {
    let letters = text
        .trim()
        .strip_prefix(SHARE_CODE_PREFIX)?
        .replace('-', "");
    match_code(text)?;
    let groups: Vec<&str> = (0..SHARE_CODE_LETTER_COUNT)
        .step_by(SHARE_CODE_GROUP)
        .map(|start| &letters[start..start + SHARE_CODE_GROUP])
        .collect();
    Some(format!("{SHARE_CODE_PREFIX}-{}", groups.join("-")))
}

/// The big number the letters spell, highest byte first. The last letter is
/// the highest digit. A number too big for the bytes is no code.
fn number_spelled(letters: &[u8]) -> Option<[u8; SHARE_CODE_BYTES]> {
    let mut number = [0u8; SHARE_CODE_BYTES];
    for letter in letters.iter().rev() {
        let digit = SHARE_CODE_LETTERS
            .iter()
            .position(|known| known == letter)?;
        let carry = times_and_plus(&mut number, SHARE_CODE_LETTERS.len(), digit);
        if carry != 0 {
            return None;
        }
    }
    Some(number)
}

/// `number = number * times + plus`, in place; returns what did not fit.
fn times_and_plus(number: &mut [u8], times: usize, plus: usize) -> usize {
    let mut carry = plus;
    for byte in number.iter_mut().rev() {
        let value = usize::from(*byte) * times + carry;
        *byte = (value & 0xff) as u8;
        carry = value >> 8;
    }
    carry
}

/// The big number's bytes are highest first, and each id inside it is
/// written lowest byte first.
fn u64_lowest_first(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .rev()
        .fold(0, |value, byte| (value << 8) | u64::from(*byte))
}
