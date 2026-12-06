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
    /// Italian codice fiscale.
    ItTaxCode,
    /// French numéro de sécurité sociale (NIR).
    FrSocialSecurity,
}

impl AutoKind {
    pub const ALL: [AutoKind; 6] = [
        AutoKind::Email,
        AutoKind::Phone,
        AutoKind::Iban,
        AutoKind::Card,
        AutoKind::ItTaxCode,
        AutoKind::FrSocialSecurity,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AutoKind::Email => "EMAIL",
            AutoKind::Phone => "PHONE",
            AutoKind::Iban => "IBAN",
            AutoKind::Card => "CARD",
            AutoKind::ItTaxCode => "TAX_CODE",
            AutoKind::FrSocialSecurity => "SOCIAL_SECURITY",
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
            AutoKind::ItTaxCode => (
                4,
                r"(?i)\b[A-Z]{6}[0-9LMNPQRSTUV]{2}[ABCDEHLMPRST][0-9LMNPQRSTUV]{2}[A-Z][0-9LMNPQRSTUV]{3}[A-Z]\b",
            ),
            AutoKind::FrSocialSecurity => (
                5,
                r"\b[12][ ]?\d{2}[ ]?(?:0[1-9]|1[0-2]|[2-9]\d)[ ]?(?:\d{2}|2A|2B)[ ]?\d{3}[ ]?\d{3}(?:[ ]?\d{2})?\b",
            ),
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
            _ => true,
        }
    }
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

/// Finds every rule and automatic hit in `text`. Overlapping hits are resolved:
/// rules first, then the longest hit, then the earliest.
pub fn find_hits(text: &str, rules: &[Rule], auto: &[AutoKind]) -> Vec<TextHit> {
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

    let mut hits: Vec<(u8, TextHit)> = Vec::new();
    for rule in rules.iter().filter(|r| r.enabled) {
        let Some(re) = rule_regex(&rule.text) else {
            continue;
        };
        for m in re.find_iter(text) {
            hits.push((
                0,
                TextHit {
                    start: byte_to_char[m.start()],
                    end: byte_to_char[m.end()],
                    kind: sanitize_label(&rule.label),
                    source: Source::Rule {
                        rule_id: rule.id.clone(),
                    },
                    text: m.as_str().to_owned(),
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
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].text, "MARIO\nRossi");
        assert_eq!(hits[0].kind, "PERSON");
    }

    #[test]
    fn rule_matches_whole_words_only() {
        let hits = find_hits("Rossini and Rossi", &[rule("1", "Rossi", "PERSON")], &[]);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].start, 12);
    }

    #[test]
    fn auto_kinds() {
        let text = "Mail a.b@example.com, IBAN IT60 X054 2811 1010 0000 0123 456, card 4111 1111 1111 1111, \
                    tel +33 6 12 34 56 78, cell 333 1234567, CF RSSMRA85T10A562S, NIR 1 85 05 78 006 084 36, \
                    total 1 250,00 EUR on 12/03/2024";
        let hits = find_hits(text, &[], &AutoKind::ALL);
        let kinds: Vec<&str> = hits.iter().map(|h| h.kind.as_str()).collect();
        assert_eq!(
            kinds,
            [
                "EMAIL",
                "IBAN",
                "CARD",
                "PHONE",
                "PHONE",
                "TAX_CODE",
                "SOCIAL_SECURITY"
            ],
            "{hits:#?}"
        );
    }

    #[test]
    fn invalid_iban_and_card_are_ignored() {
        let hits = find_hits(
            "IT60 X054 2811 1010 0000 0123 457 and 4111 1111 1111 1112",
            &[],
            &[AutoKind::Iban, AutoKind::Card],
        );
        assert!(hits.is_empty(), "{hits:#?}");
    }

    #[test]
    fn rules_win_over_auto() {
        let hits = find_hits(
            "write to a.b@example.com",
            &[rule("1", "a.b@example.com", "CONTACT")],
            &[AutoKind::Email],
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, "CONTACT");
    }
}
