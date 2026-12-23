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

const HORIZONTAL: &str = r"\t\x20\x{A0}\x{1680}\x{180E}\x{2000}-\x{200A}\x{202F}\x{205F}\x{3000}";
const VERTICAL: &str = r"\n\x0B\x0C\r\x{85}\x{2028}\x{2029}";

/// Classe POSIX, pour tout Unicode comme dans PCRE2 ; `fancy-regex` s'en tient à l'ASCII.
fn posix_class(name: &str) -> Option<&'static str> {
    Some(match name {
        "alpha" => r"\p{L}",
        "alnum" => r"\p{L}\p{N}",
        "word" => r"\p{L}\p{N}\p{Mn}\p{Pc}",
        "digit" => r"\p{Nd}",
        "upper" => r"\p{Lu}",
        "lower" => r"\p{Ll}",
        "space" => r"\s",
        "blank" => HORIZONTAL,
        "punct" => r"\p{P}$+<=>\^`|~",
        "graph" => r"\p{L}\p{M}\p{N}\p{P}\p{S}\p{Cf}",
        "print" => r"\p{L}\p{M}\p{N}\p{P}\p{S}\p{Cf}\p{Zs}",
        _ => return None,
    })
}
fn identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_alphabetic() || c == '_') && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// Écritures de PCRE2 que `fancy-regex` comprend autrement, ou pas du tout : `\h` y est un chiffre hexadécimal, `\<`
/// un début de mot, `(?R)` une option, et `^` y trouve une ligne après le dernier saut de ligne.
fn from_pcre(p: &str, multi_line: bool) -> Result<String, String> {
    let mut o = String::with_capacity(p.len());
    let mut class = 0usize; // position dans une classe : 0 dehors
    let mut chars = p.chars();
    let skip = |chars: &mut std::str::Chars, n: usize| chars.by_ref().take(n).for_each(drop);
    while let Some(c) = chars.next() {
        let rest = chars.as_str();
        if c != '\\' {
            match (c, class) {
                ('[', 0) if rest.starts_with("[:<:]]") || rest.starts_with("[:>:]]") => {
                    o += if rest.starts_with("[:<") { r"\b(?=\w)" } else { r"\b(?<=\w)" };
                    skip(&mut chars, 6)
                }
                ('[', 0) => {
                    class = 1;
                    o.push(c);
                    if rest.starts_with('^') {
                        o.extend(chars.next())
                    }
                    if chars.as_str().starts_with(']') {
                        chars.next();
                        o += r"\]" // littéral en tête de classe
                    }
                }
                ('[', _) if rest.starts_with(':') => {
                    // classe POSIX, jusqu'à « :] »
                    let inner = rest.split_inclusive(']').next().unwrap_or(rest);
                    let name = inner.trim_start_matches(':').trim_end_matches(":]");
                    match posix_class(name.trim_start_matches('^')) {
                        Some(set) => o += &format!("[{}{set}]", if name.starts_with('^') { "^" } else { "" }),
                        None => o.extend(["[", inner]),
                    }
                    skip(&mut chars, inner.chars().count())
                }
                ('[', _) => o += r"\[",
                ('&' | '~', _) if class > 0 => o.extend(['\\', c]), // opérateurs d'ensembles
                (']', _) => {
                    class = 0;
                    o.push(c)
                }
                ('^', 0) if multi_line => o += r"(?:^(?!\z)|\A)", // pas de ligne après le dernier saut de ligne
                ('$', 0) if !multi_line => o += r"(?=(?:\r\n|[\r\n])?\z)", // aussi devant un saut de ligne final
                ('(', 0) if rest.starts_with("?R)") || rest.starts_with("?0)") => return Err(msg!("unsupported regular expression")),
                ('(', 0) if rest.starts_with("?(") => {
                    // condition sur un groupe nommé : (?(nom)…) s'écrit ici (?(<nom>)…)
                    let name = rest[2..].split(')').next().unwrap_or("");
                    let recursion = name == "DEFINE" || name.strip_prefix('R').is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
                    o.push(c);
                    if identifier(name) && !recursion {
                        o += &format!("?(<{name}>");
                        skip(&mut chars, 2 + name.chars().count())
                    }
                }
                _ => o.push(c),
            }
            continue;
        }
        let Some(n) = chars.next() else {
            o.push('\\');
            break;
        };
        let rest = chars.as_str();
        let braced = rest.strip_prefix('{').and_then(|r| r.split_once('}')).map(|r| r.0);
        let mut code = |o: &mut String, value: Option<u32>, used: usize| match value {
            Some(v) => {
                *o += &format!(r"\x{{{v:X}}}");
                skip(&mut chars, used)
            }
            None => o.extend(['\\', n]),
        };
        let set = match n {
            'h' | 'H' => HORIZONTAL,
            'v' | 'V' => VERTICAL,
            'Q' => {
                let text = rest.split(r"\E").next().unwrap_or("");
                o += &fancy_regex::escape(text);
                skip(&mut chars, text.chars().count() + if text.len() < rest.len() { 2 } else { 0 });
                continue;
            }
            'E' => continue,
            '<' | '>' => {
                o.push(n); // littéral
                continue;
            }
            // un caractère par son numéro : \N{U+20AC}, \o{101}, \012, \cA
            'N' => {
                let hex = braced.and_then(|b| b.strip_prefix("U+"));
                code(&mut o, hex.and_then(|h| u32::from_str_radix(h, 16).ok()), braced.map_or(0, |b| b.len() + 2));
                continue;
            }
            'o' => {
                code(&mut o, braced.and_then(|b| u32::from_str_radix(b, 8).ok()), braced.map_or(0, |b| b.len() + 2));
                continue;
            }
            '0' => {
                let digits = rest.bytes().take(2).take_while(|b| (b'0'..=b'7').contains(b)).count();
                code(&mut o, u32::from_str_radix(&rest[..digits], 8).ok().or(Some(0)), digits);
                continue;
            }
            'c' => {
                let control = rest.bytes().next().filter(u8::is_ascii_graphic).map(|b| u32::from(b.to_ascii_uppercase() ^ 0x40));
                code(&mut o, control, 1);
                continue;
            }
            // propriété Unicode, recopiée : \p{^Greek}
            'p' | 'P' if braced.is_some() => {
                let inside = braced.unwrap_or("");
                o += &format!(r"\{n}{{{inside}}}");
                skip(&mut chars, inside.chars().count() + 2);
                continue;
            }
            // référence entre accolades : \g{1}, \g{nom}, \k{nom}
            'g' | 'k' => {
                match braced {
                    Some(b) if !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit()) => o += &format!(r"(?:\{b})"),
                    Some(b) if identifier(b) => o += &format!(r"\k<{b}>"),
                    _ => {
                        o.extend(['\\', n]);
                        continue;
                    }
                }
                skip(&mut chars, braced.map_or(0, |b| b.chars().count() + 2));
                continue;
            }
            _ => {
                o.extend(['\\', n]);
                continue;
            }
        };
        let negated = n.is_ascii_uppercase();
        if class == 0 || negated { o += &format!("[{}{set}]", if negated { "^" } else { "" }) } else { o += set }
    }
    Ok(o)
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
        from_pcre(&rule.find, true)?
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
    Ok(compile(&from_pcre(pattern, false)?, false, case_sensitive, false)?.is_match(text).unwrap_or(false))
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
