//! Finding sensitive text in plain strings.
//!
//! This module knows nothing about PDFs: it receives the text of a page and
//! returns character ranges. The PDF layer maps those ranges back to positions
//! on the page.

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// A word or phrase the user always wants removed, with the label shown in its place.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Rule {
    pub id: String,
    pub text: String,
    /// Label kind written in the document, for example `PERSON` or `COMPANY`.
    pub label: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

/// Data types found automatically, without being in the word list.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AutoKind {
    Email,
    Phone,
    Iban,
    Card,
    /// Personal identification numbers: tax codes, social security numbers,
    /// national ID numbers (IT, FR, US, ES, UK formats).
    #[serde(alias = "it_tax_code", alias = "fr_social_security")]
    PersonalId,
    /// Street addresses, postal codes with city.
    Address,
}

/// Street name and number (IT/ES/PT, FR, EN, DE styles), UK postcodes and
/// "postal code + city".
const ADDRESS_PATTERN: &str = concat!(
    // Via Roma 12, Via Giuseppe Garibaldi, 15/A, Calle Mayor 3
    r"(?i:\b(?:via|viale|piazza|piazzale|corso|largo|vicolo|strada|contrada|calle|avenida|avda|paseo|plaza|rua|travessa)\s+[\p{L}'.\-]+(?:\s+[\p{L}'.\-]+){0,3}\s*,?\s*(?:n\.?\s*|nº\s*)?\d{1,4}(?:\s?/\s?[A-Za-z]\b|[A-Za-z]\b|\s?bis\b)?)",
    // 12 rue de la Paix, 4 bis avenue Foch
    r"|(?i:\b\d{1,4}(?:\s?(?:bis|ter|quater))?,?\s+(?:rue|avenue|av\.?|boulevard|bd|chemin|impasse|allée|place|quai|route|cours|passage|square|rond-point)\s+[\p{L}'.\-]+(?:\s+[\p{L}'.\-]+){0,4})",
    // 221B Baker Street, 10 Downing St
    r"|(?i:\b\d{1,5}[A-Za-z]?\s+(?:[\p{L}'.\-]+\s+){1,3}(?:street|st|road|rd|avenue|ave|lane|ln|drive|dr|boulevard|blvd|court|ct|way|square|sq)\b)",
    // Hauptstraße 5, Berliner Allee 12a
    r"|(?i:\b[\p{L}\-]+(?:straße|strasse|str\.|weg|platz|allee|gasse)\s+\d{1,4}[a-z]?\b)",
    // UK postcode: SW1A 1AA
    r"|\b[A-Z]{1,2}\d[A-Z\d]?\s?\d[A-Z]{2}\b",
    // 75008 Paris, 20121 Milano
    // The city may hold lower-case links: Champagne au Mont d'Or, Aix en Provence.
    r"|\b\d{5}[ \t]+\p{Lu}[\p{L}'’\-]+(?:[ \t]+(?:(?:au|aux|sur|sous|en|les|le|la|du|de|des|di|del|della|dei|lès|lez)[ \t]+|[dl]['’])?\p{Lu}[\p{L}'’\-]+){0,5}",
);

impl AutoKind {
    pub const ALL: [AutoKind; 6] = [
        AutoKind::Email,
        AutoKind::Phone,
        AutoKind::Iban,
        AutoKind::Card,
        AutoKind::PersonalId,
        AutoKind::Address,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AutoKind::Email => "EMAIL",
            AutoKind::Phone => "PHONE",
            AutoKind::Iban => "IBAN",
            AutoKind::Card => "CARD",
            AutoKind::PersonalId => "ID_NUMBER",
            AutoKind::Address => "ADDRESS",
        }
    }

    fn regex(self) -> &'static Regex {
        static CELLS: [OnceLock<Regex>; 6] = [
            OnceLock::new(),
            OnceLock::new(),
            OnceLock::new(),
            OnceLock::new(),
            OnceLock::new(),
            OnceLock::new(),
        ];
        let (idx, pattern) = match self {
            AutoKind::Email => (0, r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}"),
            AutoKind::Phone => (
                1,
                // International (+33 6 12 34 56 78), French national (06 12 34 56 78),
                // Italian mobile (333 1234567) and landline (02 12345678).
                r"(?:\+\d{1,3}[\s.\-]?(?:\(0\)[\s.\-]?)?\d{1,4}(?:[\s.\-]?\d{2,4}){2,4}|\b0[1-9](?:[\s.\-]?\d{2}){4}\b|\b3\d{2}[\s.\-]?\d{6,7}\b|\b0\d{1,3}[\s.\-]\d{5,8}\b)",
            ),
            AutoKind::Iban => (
                2,
                r"\b[A-Z]{2}\d{2}(?:[ ]?[A-Z0-9]{4}){2,7}(?:[ ]?[A-Z0-9]{1,4})?\b",
            ),
            AutoKind::Card => (3, r"\b\d(?:[ \-]?\d){12,18}\b"),
            AutoKind::PersonalId => (
                4,
                // Italian codice fiscale, French NIR, US SSN, Spanish DNI/NIE,
                // UK National Insurance number.
                r"(?:(?i:\b[A-Z]{6}[0-9LMNPQRSTUV]{2}[ABCDEHLMPRST][0-9LMNPQRSTUV]{2}[A-Z][0-9LMNPQRSTUV]{3}[A-Z]\b)|\b[12][ ]?\d{2}[ ]?(?:0[1-9]|1[0-2]|[2-9]\d)[ ]?(?:\d{2}|2A|2B)[ ]?\d{3}[ ]?\d{3}(?:[ ]?\d{2})?\b|\b\d{3}-\d{2}-\d{4}\b|\b\d{8}[A-Z]\b|\b[XYZ]\d{7}[A-Z]\b|\b[A-CEGHJ-PR-TW-Z]{2}[ ]?\d{2}[ ]?\d{2}[ ]?\d{2}[ ]?[A-D]\b)",
            ),
            AutoKind::Address => (5, ADDRESS_PATTERN),
        };
        CELLS[idx].get_or_init(|| Regex::new(pattern).expect("valid built-in pattern"))
    }

    /// Extra checks that cut false positives (checksums, digit counts).
    fn accept(self, found: &str) -> bool {
        let digits: String = found.chars().filter(|c| c.is_ascii_digit()).collect();
        match self {
            AutoKind::Iban => iban_valid(found),
            AutoKind::Card => (13..=19).contains(&digits.len()) && luhn_valid(&digits),
            AutoKind::Phone => (9..=15).contains(&digits.len()),
            AutoKind::PersonalId => spanish_id_ok(found),
            AutoKind::Address => !looks_like_amount(found),
            _ => true,
        }
    }
}

/// Spanish DNI/NIE carry a check letter; every other format passes.
fn spanish_id_ok(s: &str) -> bool {
    const LETTERS: &[u8] = b"TRWAGMYFPDXBNJZSQVHLCKE";
    let b = s.as_bytes();
    let shape = |start: usize, digits: usize| {
        b.len() == start + digits + 1 && b[start..start + digits].iter().all(u8::is_ascii_digit)
    };
    let number = if shape(0, 8) && b[8].is_ascii_uppercase() {
        s[..8].parse::<u32>().ok()
    } else if matches!(b.first(), Some(b'X' | b'Y' | b'Z')) && shape(1, 7) {
        let prefix = match b[0] {
            b'X' => 0,
            b'Y' => 1,
            _ => 2,
        };
        s[1..8].parse::<u32>().ok().map(|n| prefix * 10_000_000 + n)
    } else {
        return true;
    };
    match number {
        Some(n) => LETTERS[(n % 23) as usize] == b[b.len() - 1],
        None => false,
    }
}

/// "10000 Euro" looks like "postal code + city" but is an amount.
fn looks_like_amount(s: &str) -> bool {
    let mut parts = s.split_whitespace();
    let first_is_number = parts.next().is_some_and(|p| p.chars().all(|c| c.is_ascii_digit()));
    let word = parts.next().unwrap_or("").to_lowercase();
    first_is_number
        && parts.next().is_none()
        && ["euro", "euros", "eur", "usd", "dollars", "dollar", "gbp", "pounds", "chf", "kg", "km"]
            .contains(&word.as_str())
}

fn iban_valid(s: &str) -> bool {
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() < 15 || compact.len() > 34 {
        return false;
    }
    let rearranged = format!("{}{}", &compact[4..], &compact[..4]);
    let mut rem: u32 = 0;
    for c in rearranged.chars() {
        let v = match c {
            '0'..='9' => c as u32 - '0' as u32,
            'A'..='Z' => c as u32 - 'A' as u32 + 10,
            _ => return false,
        };
        rem = if v >= 10 {
            (rem * 100 + v) % 97
        } else {
            (rem * 10 + v) % 97
        };
    }
    rem == 1
}

fn luhn_valid(digits: &str) -> bool {
    let mut sum = 0;
    for (i, c) in digits.chars().rev().enumerate() {
        let mut d = c.to_digit(10).unwrap_or(0);
        if i % 2 == 1 {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
    }
    sum % 10 == 0
}

/// Where a hit came from. Rules win over automatic detection when they overlap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Source {
    Rule { rule_id: String },
    Auto { kind: AutoKind },
    Manual,
}

/// A hit inside one string, as a range of `char` indices (not bytes).
#[derive(Debug, Clone, PartialEq)]
pub struct TextHit {
    pub start: usize,
    pub end: usize,
    pub kind: String,
    pub source: Source,
    pub text: String,
}

/// Builds the matcher for a user rule: case-insensitive, any run of spaces or
/// line breaks counts as one space, and whole words only at word edges.
pub fn rule_regex(text: &str) -> Option<Regex> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<String> = trimmed.split_whitespace().map(regex::escape).collect();
    let mut pattern = parts.join(r"\s+");
    let first_is_word = trimmed.chars().next().is_some_and(|c| c.is_alphanumeric());
    let last_is_word = trimmed.chars().last().is_some_and(|c| c.is_alphanumeric());
    if first_is_word {
        pattern = format!(r"\b{pattern}");
    }
    if last_is_word {
        pattern = format!(r"{pattern}\b");
    }
    RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .build()
        .ok()
}

/// Lower case, accents removed, only letters and digits: "Rössi," -> "rossi".
fn fold(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.nfd()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn edit_distance(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != cb))
                .min(prev[j + 1] + 1)
                .min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Every place `needle` appears in `text`, as char ranges.
///
/// Exact matches first (case-insensitive, any spacing). With `fuzzy` (text
/// read by OCR) also groups of words that are almost the same, ignoring
/// accents and punctuation and allowing about one wrong letter in five:
/// OCR often reads "Rossi" as "Rossl" or "R0ssi".
pub fn find_spans(text: &str, needle: &str, fuzzy: bool) -> Vec<(usize, usize)> {
    let byte_to_char = char_index(text);
    let mut spans: Vec<(usize, usize)> = match rule_regex(needle) {
        Some(re) => re
            .find_iter(text)
            .map(|m| (byte_to_char[m.start()], byte_to_char[m.end()]))
            .collect(),
        None => return Vec::new(),
    };
    if !fuzzy {
        return spans;
    }
    let target: Vec<char> = fold(needle).chars().collect();
    let n_words = needle.split_whitespace().count().max(1);
    if target.len() < 4 {
        return spans;
    }
    let allowed = (target.len() / 5).max(1);
    // Words with their char ranges.
    let chars: Vec<char> = text.chars().collect();
    let mut words: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() {
            i += 1;
        }
        words.push((start, i));
    }
    // Windows of the same number of words, plus one more or one less, since
    // OCR sometimes splits or joins words.
    for size in [n_words, n_words + 1, n_words.saturating_sub(1).max(1)] {
        for w in 0..words.len() {
            if w + size > words.len() {
                break;
            }
            let (start, _) = words[w];
            let (_, end) = words[w + size - 1];
            let candidate: String = chars[start..end].iter().collect();
            let folded: Vec<char> = fold(&candidate).chars().collect();
            if folded.len().abs_diff(target.len()) > allowed {
                continue;
            }
            if edit_distance(&folded, &target) > allowed {
                continue;
            }
            // Trim punctuation at the edges so "Rossi," keeps its comma.
            let mut s = start;
            let mut e = end;
            while s < e && !chars[s].is_alphanumeric() {
                s += 1;
            }
            while e > s && !chars[e - 1].is_alphanumeric() {
                e -= 1;
            }
            if spans.iter().all(|&(a, b)| e <= a || s >= b) {
                spans.push((s, e));
            }
        }
    }
    spans.sort();
    spans
}

fn char_index(text: &str) -> Vec<usize> {
    let mut byte_to_char = vec![0usize; text.len() + 1];
    let mut ci = 0;
    for (bi, ch) in text.char_indices() {
        for b in bi..bi + ch.len_utf8() {
            byte_to_char[b] = ci;
        }
        ci += 1;
    }
    byte_to_char[text.len()] = ci;
    byte_to_char
}

/// Finds every rule and automatic hit in `text`. Overlapping hits are resolved:
/// rules first, then the longest hit, then the earliest. `fuzzy` allows small
/// OCR mistakes in rule matches (see [`find_spans`]).
pub fn find_hits(text: &str, rules: &[Rule], auto: &[AutoKind], fuzzy: bool) -> Vec<TextHit> {
    // Byte offset -> char index table, so the PDF layer can work in chars.
    let mut byte_to_char = vec![0usize; text.len() + 1];
    let mut ci = 0;
    for (bi, ch) in text.char_indices() {
        for b in bi..bi + ch.len_utf8() {
            byte_to_char[b] = ci;
        }
        ci += 1;
    }
    byte_to_char[text.len()] = ci;

    let chars: Vec<char> = text.chars().collect();
    let mut hits: Vec<(u8, TextHit)> = Vec::new();
    for rule in rules.iter().filter(|r| r.enabled) {
        for (start, end) in find_spans(text, &rule.text, fuzzy) {
            hits.push((
                0,
                TextHit {
                    start,
                    end,
                    kind: sanitize_label(&rule.label),
                    source: Source::Rule {
                        rule_id: rule.id.clone(),
                    },
                    text: chars[start..end].iter().collect(),
                },
            ));
        }
    }
    for &kind in auto {
        for m in kind.regex().find_iter(text) {
            if !kind.accept(m.as_str()) {
                continue;
            }
            hits.push((
                1,
                TextHit {
                    start: byte_to_char[m.start()],
                    end: byte_to_char[m.end()],
                    kind: kind.label().to_owned(),
                    source: Source::Auto { kind },
                    text: m.as_str().to_owned(),
                },
            ));
        }
    }

    hits.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then((b.1.end - b.1.start).cmp(&(a.1.end - a.1.start)))
            .then(a.1.start.cmp(&b.1.start))
    });
    let mut kept: Vec<TextHit> = Vec::new();
    for (_, hit) in hits {
        if kept
            .iter()
            .all(|k| hit.end <= k.start || hit.start >= k.end)
        {
            kept.push(hit);
        }
    }
    kept.sort_by_key(|h| h.start);
    kept
}

/// Labels are written into the PDF, so keep them to plain upper-case ASCII.
pub fn sanitize_label(label: &str) -> String {
    let cleaned: String = label
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('_').to_owned();
    if cleaned.is_empty() {
        "REDACTED".to_owned()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: &str, text: &str, label: &str) -> Rule {
        Rule {
            id: id.into(),
            text: text.into(),
            label: label.into(),
            enabled: true,
        }
    }

    #[test]
    fn rule_is_case_insensitive_and_spans_line_breaks() {
        let hits = find_hits(
            "Signed by MARIO\nRossi today",
            &[rule("1", "Mario Rossi", "person")],
            &[],
            false,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].text, "MARIO\nRossi");
        assert_eq!(hits[0].kind, "PERSON");
    }

    #[test]
    fn rule_matches_whole_words_only() {
        let hits = find_hits(
            "Rossini and Rossi",
            &[rule("1", "Rossi", "PERSON")],
            &[],
            false,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].start, 12);
    }

    #[test]
    fn auto_kinds() {
        let text = "Mail a.b@example.com, IBAN IT60 X054 2811 1010 0000 0123 456, card 4111 1111 1111 1111, \
                    tel +33 6 12 34 56 78, cell 333 1234567, CF RSSMRA85T10A562S, NIR 1 85 05 78 006 084 36, \
                    total 1 250,00 EUR on 12/03/2024";
        let hits = find_hits(text, &[], &AutoKind::ALL, false);
        let kinds: Vec<&str> = hits.iter().map(|h| h.kind.as_str()).collect();
        assert_eq!(
            kinds,
            [
                "EMAIL",
                "IBAN",
                "CARD",
                "PHONE",
                "PHONE",
                "ID_NUMBER",
                "ID_NUMBER"
            ],
            "{hits:#?}"
        );
    }

    #[test]
    fn ids_and_addresses() {
        let text = "SSN 078-05-1120, DNI 12345678Z, NIE X1234567L, wrong DNI 12345678A, \
                    Via Giuseppe Garibaldi, 15/A, 20121 Milano; 12 rue de la Paix, 75002 Paris; \
                    221B Baker Street; Hauptstraße 5; Via Roma 12; paid 10000 Euro; \
                    69410 Champagne au Mont d'Or, tel; 13100 Aix en Provence; 59000 Villeneuve-d'Ascq; \
                    38000 Grenoble\nTotal";
        let hits = find_hits(text, &[], &[AutoKind::PersonalId, AutoKind::Address], false);
        let found: Vec<(&str, &str)> = hits.iter().map(|h| (h.kind.as_str(), h.text.as_str())).collect();
        for want in [
            ("ID_NUMBER", "078-05-1120"),
            ("ID_NUMBER", "12345678Z"),
            ("ADDRESS", "Via Giuseppe Garibaldi, 15/A"),
            ("ADDRESS", "20121 Milano"),
            ("ADDRESS", "12 rue de la Paix"),
            ("ADDRESS", "75002 Paris"),
            ("ADDRESS", "221B Baker Street"),
            ("ADDRESS", "Hauptstraße 5"),
            ("ADDRESS", "Via Roma 12"),
            ("ADDRESS", "69410 Champagne au Mont d'Or"),
            ("ADDRESS", "13100 Aix en Provence"),
            ("ADDRESS", "59000 Villeneuve-d'Ascq"),
            ("ADDRESS", "38000 Grenoble"),
        ] {
            assert!(found.contains(&want), "missing {want:?} in {found:#?}");
        }
        assert!(!found.iter().any(|f| f.1 == "12345678A"), "{found:#?}");
        assert!(!found.iter().any(|f| f.1.contains("Euro")), "{found:#?}");
    }

    #[test]
    fn invalid_iban_and_card_are_ignored() {
        let hits = find_hits(
            "IT60 X054 2811 1010 0000 0123 457 and 4111 1111 1111 1112",
            &[],
            &[AutoKind::Iban, AutoKind::Card],
            false,
        );
        assert!(hits.is_empty(), "{hits:#?}");
    }

    #[test]
    fn ocr_mistakes_still_match() {
        let r = [rule("1", "Mario Rossi", "PERSON")];
        let text = "Patient: Mar1o Rossl, born in Róma";
        assert!(find_hits(text, &r, &[], false).is_empty());
        let hits = find_hits(text, &r, &[], true);
        assert_eq!(hits.len(), 1, "{hits:#?}");
        assert_eq!(hits[0].text, "Mar1o Rossl");
        // A different name is not matched.
        assert!(find_hits("Maria Bianchi", &r, &[], true).is_empty());
        // Accents and a split word.
        let hits = find_hits("Firmato: Ma rio Rossì.", &r, &[], true);
        assert_eq!(hits.len(), 1, "{hits:#?}");
    }

    #[test]
    fn rules_win_over_auto() {
        let hits = find_hits(
            "write to a.b@example.com",
            &[rule("1", "a.b@example.com", "CONTACT")],
            &[AutoKind::Email],
            false,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, "CONTACT");
    }
}
