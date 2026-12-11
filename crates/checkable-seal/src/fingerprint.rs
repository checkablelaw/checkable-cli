use crate::{Refused, Why};
use sha2::{Digest, Sha256};

/// A SHA-256 value. It reads 64 hex characters in either case, bare or after `sha256:`, and prints `sha256:` and 64
/// lowercase hex characters. A short form, white space or another algorithm is refused, never trimmed or guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    pub fn of(bytes: &[u8]) -> Self {
        Fingerprint(Sha256::digest(bytes).into())
    }

    /// Reads either spelling.
    ///
    /// # Errors
    ///
    /// `unknown_prefix`, `wrong_length` or `not_hex`, as `vectors/fingerprint.json` names them.
    pub fn read(written: &str) -> Result<Self, Refused> {
        let hex = match written.split_once(':') {
            Some(("sha256", hex)) => hex,
            Some((prefix, _)) => {
                return Err(Refused::new(
                    Why::UnknownPrefix,
                    format!("A fingerprint is written after 'sha256:' or bare, never after '{prefix}:'."),
                ));
            }
            None => written,
        };
        if hex.len() != 64 {
            return Err(Refused::new(
                Why::WrongLength,
                format!("A fingerprint is 64 hex characters, {} given.", hex.len()),
            ));
        }
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Refused::new(
                Why::NotHex,
                "A fingerprint is written in hex characters alone.",
            ));
        }
        let mut bytes = [0u8; 32];
        for (i, pair) in hex.as_bytes().chunks(2).enumerate() {
            bytes[i] = (nibble(pair[0]) << 4) | nibble(pair[1]);
        }
        Ok(Fingerprint(bytes))
    }

    pub fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The 64 lowercase hex characters, without the prefix.
    pub fn hex(&self) -> String {
        self.0
            .iter()
            .flat_map(|b| [crate::HEX[usize::from(b >> 4)], crate::HEX[usize::from(b & 0xf)]])
            .map(char::from)
            .collect()
    }
}

fn nibble(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        _ => c - b'A' + 10,
    }
}

impl std::fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "sha256:{}", self.hex())
    }
}
