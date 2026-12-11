//! The tag check of core 6.2: whether the number of the target's unit is a token of the words the tag encloses.

/// The words a tag encloses: its text with every markup tag removed and character references decoded.
///
/// It decodes the five XML entities, `&nbsp;` and numeric references. Any other named reference stays as written,
/// where Python's `html.unescape` would decode it.
///
/// # Errors
///
/// When the tag's bytes are not UTF-8.
pub(crate) fn words(tag: &[u8]) -> Result<String, String> {
    let text = std::str::from_utf8(tag).map_err(|e| format!("the tag is not UTF-8: {e}"))?;
    let mut bare = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        bare.push_str(&rest[..open]);
        match rest[open + 1..].find('>') {
            Some(close) if close > 0 => rest = &rest[open + close + 2..],
            _ => {
                bare.push('<');
                rest = &rest[open + 1..];
            }
        }
    }
    bare.push_str(rest);
    Ok(unescape(&bare))
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest.find(';').and_then(|end| Some((reference(&rest[1..end])?, end)));
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn reference(name: &str) -> Option<char> {
    let code = |digits: &str, radix| u32::from_str_radix(digits, radix).ok().and_then(char::from_u32);
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        _ => match name.strip_prefix('#')? {
            hex if hex.starts_with(['x', 'X']) => code(&hex[1..], 16),
            decimal => code(decimal, 10),
        },
    }
}

/// Whether `number` equals a token of `words`, without regard to case, as the token stands or with one full stop at
/// its end removed. A token is a longest run of A to Z, a to z, 0 to 9, '.' and ':'.
pub(crate) fn number_in_words(words: &str, number: &str) -> bool {
    let number = number.to_lowercase();
    words
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == ':'))
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
        .any(|t| t == number || t.strip_suffix('.') == Some(&number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_of_6_2_on_the_standards_cases() {
        for (words, number, want) in [
            ("art. 22b Sr", "22", false),
            ("artikel 30a, derde lid", "30a", true),
            ("Part XV, section 2, of the Convention", "2", true),
            ("TRIPs-overeenkomst", "1C", false),
            ("artikelen 107b.", "107B", true),
            ("Part II thereof", "II", true),
            ("artikel 7:11", "11", false),
        ] {
            assert_eq!(number_in_words(words, number), want, "{number:?} in {words:?}");
        }
    }

    #[test]
    fn only_one_full_stop_comes_off() {
        assert!(number_in_words("artikel 3.", "3"));
        assert!(!number_in_words("artikel 3..", "3"));
    }

    #[test]
    fn the_words_are_the_tags_text_with_references_decoded() {
        let tag = br#"<extref doc="x">artikel&#160;30a &amp; <nadruk>31</nadruk>, &#x41;&foo; <> 1 < 2</extref>"#;
        assert_eq!(words(tag).unwrap(), "artikel\u{a0}30a & 31, A&foo; <> 1 ");
        assert!(words(b"\xff").is_err());
    }
}
