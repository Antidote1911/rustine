//! Recherche et remplacement de texte, encodages.

use crate::Bytes;
use crate::model::{TextEntry, TextMode};
use fancy_regex::{Captures, Regex, RegexBuilder};

/// Windows-1252, 0x80 à 0x9F ; les cinq octets non attribués gardent leur valeur.
const CP1252: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018,
    0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Latin,
}

/// Fichier texte (UTF-8, UTF-16 avec BOM, sinon Windows-1252), réécrit dans son encodage.
#[derive(Clone, Debug, PartialEq)]
pub struct TextFile {
    pub encoding: Encoding,
    pub bom: bool,
    pub text: String,
}

impl TextFile {
    pub fn decode(d: &[u8]) -> Self {
        if d.len().is_multiple_of(2) && (d.starts_with(&[0xFF, 0xFE]) || d.starts_with(&[0xFE, 0xFF])) {
            let little = d[0] == 0xFF;
            let units: Vec<u16> =
                d[2..].as_chunks::<2>().0.iter().map(|c| if little { u16::from_le_bytes(*c) } else { u16::from_be_bytes(*c) }).collect();
            // Demi-codets isolés : perdus par la conversion, donc traité octet par octet.
            if let Ok(text) = String::from_utf16(&units) {
                return Self { encoding: if little { Encoding::Utf16Le } else { Encoding::Utf16Be }, bom: true, text };
            }
        }
        let body = d.strip_prefix(b"\xEF\xBB\xBF");
        if let Ok(text) = std::str::from_utf8(body.unwrap_or(d)) {
            return Self { encoding: Encoding::Utf8, bom: body.is_some(), text: text.into() };
        }
        let latin = |&b: &u8| if (0x80..0xA0).contains(&b) { CP1252[usize::from(b - 0x80)] } else { u16::from(b) };
        let text = d.iter().map(|b| char::from_u32(latin(b).into()).unwrap_or('\u{FFFD}')).collect();
        Self { encoding: Encoding::Latin, bom: false, text }
    }

    /// `None` : caractère absent de l'encodage d'origine.
    pub fn encode(&self) -> Option<Bytes> {
        let units = || std::iter::once(0xFEFF).chain(self.text.encode_utf16());
        Some(match self.encoding {
            Encoding::Utf8 => [if self.bom { &b"\xEF\xBB\xBF"[..] } else { b"" }, self.text.as_bytes()].concat(),
            Encoding::Utf16Le => units().flat_map(u16::to_le_bytes).collect(),
            Encoding::Utf16Be => units().flat_map(u16::to_be_bytes).collect(),
            Encoding::Latin => self
                .text
                .chars()
                .map(|c| match u32::from(c) {
                    v @ (0..0x80 | 0xA0..0x100) => Some(v as u8),
                    v => CP1252.iter().position(|&e| u32::from(e) == v).map(|i| 0x80 + i as u8),
                })
                .collect::<Option<_>>()?,
        })
    }
}

fn without_cr(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// Texte littéral -> expression ; « ? » : un caractère, « * » : le reste de la ligne au plus court.
fn literal_pattern(find: &str, single: bool, multi: bool) -> String {
    let mut p = String::new();
    for (i, c) in find.char_indices() {
        match c {
            '?' if single => p += r"[^\r\n]",
            '*' if multi => p += if i + 1 == find.len() { r"[^\r\n]*" } else { r"[^\r\n]*?" },
            '\n' => p += r"\r?\n",
            _ => p += &fancy_regex::escape(c.encode_utf8(&mut [0; 4])),
        }
    }
    p
}

/// Écritures de PCRE2 que `fancy-regex` comprend autrement : `\h` y est un chiffre hexadécimal, `\v` une seule espace.
fn from_pcre(p: &str) -> String {
    const HORIZONTAL: &str = r"\t\x20\x{A0}\x{1680}\x{180E}\x{2000}-\x{200A}\x{202F}\x{205F}\x{3000}";
    const VERTICAL: &str = r"\n\x0B\x0C\r\x{85}\x{2028}\x{2029}";
    let mut o = String::with_capacity(p.len());
    let mut class = 0usize; // position dans une classe : 0 dehors
    let mut chars = p.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            match (c, class) {
                ('[', 0) => {
                    class = 1;
                    o.push(c);
                    if chars.peek() == Some(&'^') {
                        o.extend(chars.next())
                    }
                    if chars.peek() == Some(&']') {
                        chars.next();
                        o += r"\]" // littéral en tête de classe
                    }
                }
                ('[', _) if chars.peek() == Some(&':') => {
                    // classe POSIX : recopiée jusqu'à « :] »
                    o.push(c);
                    for c in chars.by_ref() {
                        o.push(c);
                        if c == ']' {
                            break;
                        }
                    }
                }
                ('[', _) => o += r"\[",
                ('&' | '~', _) if class > 0 => o.extend(['\\', c]), // opérateurs d'ensembles
                (']', _) => {
                    class = 0;
                    o.push(c)
                }
                _ => o.push(c),
            }
            continue;
        }
        let Some(n) = chars.next() else {
            o.push('\\');
            break;
        };
        let set = match n {
            'h' | 'H' => HORIZONTAL,
            'v' | 'V' => VERTICAL,
            'Q' => {
                let rest: String = chars.clone().collect();
                let text = rest.split(r"\E").next().unwrap_or("");
                o += &fancy_regex::escape(text);
                for _ in 0..text.chars().count() + if text.len() < rest.len() { 2 } else { 0 } {
                    chars.next();
                }
                continue;
            }
            'E' => continue,
            _ => {
                o.extend(['\\', n]);
                continue;
            }
        };
        let negated = n.is_ascii_uppercase();
        if class == 0 || negated { o += &format!("[{}{set}]", if negated { "^" } else { "" }) } else { o += set }
    }
    o
}

fn compile(pattern: &str, multi_line: bool, case_sensitive: bool, not_empty: bool) -> Result<Regex, String> {
    // CR, LF et CRLF : « . » et « $ » ne débordent pas sur le \r des fichiers Windows.
    RegexBuilder::new(pattern)
        .crlf(true)
        .multi_line(multi_line)
        .case_insensitive(!case_sensitive)
        .find_not_empty(not_empty)
        .backtrack_limit(10_000_000)
        .build()
        .map_err(|e| msg!("invalid regular expression: {1}", e))
}

/// Remplacement d'une expression régulière : $0 à $99, ${1}, ${nom}, $$.
fn expand(r: &str, re: &Regex, caps: &Captures<str>) -> String {
    let mut o = String::new();
    let mut rest = r;
    while let Some(at) = rest.find('$') {
        o += &rest[..at];
        rest = &rest[at + 1..];
        if let Some(r) = rest.strip_prefix('$') {
            o.push('$');
            rest = r;
            continue;
        }
        let (name, next) = match rest.strip_prefix('{').map(|r| r.split_once('}')) {
            Some(Some(found)) => found,
            Some(None) => ("", rest),
            None => rest.split_at(rest.bytes().take(2).take_while(u8::is_ascii_digit).count()),
        };
        let number = name.parse::<usize>().ok().filter(|_| name.len() < 6 && name.bytes().all(|b| b.is_ascii_digit()));
        let known = number.is_some() || (!name.is_empty() && re.capture_names().flatten().any(|n| n == name));
        if !known {
            o.push('$');
            continue;
        }
        let group = number.map_or_else(|| caps.name(name), |n| caps.get(n));
        o += group.map_or("", |m| m.as_str());
        rest = next;
    }
    o + rest
}

/// Applique une règle à `text`. Renvoie le nombre de remplacements, ou pourquoi l'expression est refusée.
pub fn apply_text(text: &mut String, rule: &TextEntry) -> Result<usize, String> {
    if rule.find.is_empty() {
        return Err(msg!("empty search text"));
    }
    let mut pattern = if rule.regex {
        from_pcre(&rule.find)
    } else {
        literal_pattern(&without_cr(&rule.find), rule.single_wildcard, rule.multi_wildcard)
    };
    if rule.whole_word {
        pattern = format!(r"(?<!\w)(?:{pattern})(?!\w)")
    }
    let re = compile(&pattern, true, rule.case_sensitive, false)?;
    // Après une correspondance vide : une autre, non vide, au même endroit. Refusée si l'expression est toujours vide.
    let again = compile(&format!(r"\G(?:{pattern})"), true, rule.case_sensitive, true).ok();

    let mut with = without_cr(&rule.replace); // fins de ligne du fichier
    if text.contains("\r\n") {
        with = with.replace('\n', "\r\n")
    }
    let mut out = String::new();
    let (mut n, mut copied, mut at, mut empty) = (0, 0, 0, false);
    while at <= text.len() {
        let engine = if empty { again.as_ref() } else { Some(&re) };
        let found = engine.map(|re| re.captures_from_pos(text.as_str(), at)).transpose();
        let found = found.map_err(|_| msg!("regular expression too complex for this file"))?.flatten();
        let Some(caps) = found else {
            if !empty || at >= text.len() {
                break;
            }
            empty = false; // correspondance vide déjà traitée ici : avancer d'un caractère
            // jamais entre \r et \n
            at += if text[at..].starts_with("\r\n") { 2 } else { text[at..].chars().next().map_or(1, char::len_utf8) };
            continue;
        };
        let m = caps.get(0).expect("groupe 0");
        if m.end() < m.start() || m.start() < copied {
            return Err(msg!("unsupported regular expression")); // \K dans une assertion
        }
        out += &text[copied..m.start()];
        let r = if rule.regex { expand(&with, &re, &caps) } else { with.clone() };
        match rule.mode {
            TextMode::Replace => out += &r,
            TextMode::InsertBefore => out.extend([&r, m.as_str()]),
            TextMode::InsertAfter => out.extend([m.as_str(), &r]),
            TextMode::Delete => {}
        }
        n += 1;
        empty = m.start() == m.end();
        (copied, at) = (m.end(), m.end());
    }
    if n > 0 {
        out += &text[copied..];
        *text = out;
    }
    Ok(n)
}

/// Texte entier correspondant (contrôles du registre, noms de fichiers).
pub fn matches_whole(text: &str, pattern: &str, case_sensitive: bool, single: bool, multi: bool) -> bool {
    compile(&format!(r"\A(?:{})\z", literal_pattern(pattern, single, multi)), false, case_sensitive, false)
        .is_ok_and(|re| re.is_match(text).unwrap_or(false))
}
pub fn matches_regex(text: &str, pattern: &str, case_sensitive: bool) -> Result<bool, String> {
    Ok(compile(&from_pcre(pattern), false, case_sensitive, false)?.is_match(text).unwrap_or(false))
}

/// Découpe des arguments aux espaces ; les guillemets les groupent.
pub fn split_quoted(s: &str) -> Vec<String> {
    let (mut out, mut current, mut quoted) = (vec![], None::<String>, false);
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                current.get_or_insert_default();
            }
            ' ' | '\t' if !quoted => out.extend(current.take()),
            c => current.get_or_insert_default().push(c),
        }
    }
    out.extend(current);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn parameters() {
        let split = super::split_quoted(r#"  a "b c" d"e f"g ""  "#);
        assert_eq!(split, ["a", "b c", "de fg", ""]);
    }
}
