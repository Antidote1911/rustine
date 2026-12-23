//! Fichiers .reg.

use crate::Bytes;
use crate::binary::{Pattern, from_wide, parse_hex, wide};
use crate::text::TextFile;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RegKind {
    CreateKey,
    DeleteKey,
    SetValue,
    DeleteValue,
}

/// Valeur du registre ; les chaînes sont en UTF-16LE terminées par un zéro.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegValue {
    pub kind: u32,
    pub data: Bytes,
}
impl RegValue {
    /// REG_SZ : texte ; nombres : décimal ; binaire : hexadécimal.
    pub fn text(&self) -> String {
        match (self.kind, self.data.as_slice()) {
            (4, [a, b, c, d, ..]) => u32::from_le_bytes([*a, *b, *c, *d]).to_string(),
            (11, d) if d.len() >= 8 => u64::from_le_bytes(d[..8].try_into().unwrap()).to_string(),
            (1 | 2 | 7, d) => {
                let u = from_wide(d);
                let end = u.iter().rposition(|&c| c != 0).map_or(0, |i| i + 1);
                String::from_utf16_lossy(&u[..end]).replace('\0', "\n") // REG_MULTI_SZ
            }
            (_, d) => d.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegOp {
    pub kind: RegKind,
    pub key: String,
    /// Vide : valeur par défaut.
    pub name: String,
    pub value: RegValue,
}

/// Chaîne entre guillemets au début de `s`, et ce qui la suit.
fn quoted(s: &str) -> Option<(String, &str)> {
    let mut o = String::new();
    let mut chars = s.strip_prefix('"')?.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some((o, chars.as_str())),
            '\\' => o.push(chars.next().unwrap_or('\\')),
            _ => o.push(c),
        }
    }
    None
}

const BLANK: [char; 3] = [' ', '\t', '\r'];

/// `transform` reçoit le texte de chaque chaîne (clé, nom, valeur), séquences d'échappement déjà décodées ;
/// il renvoie `None` pour abandonner.
pub fn parse_reg(text: &str, transform: &mut dyn FnMut(&str) -> Option<String>) -> Result<Vec<RegOp>, String> {
    let mut lines: Vec<(usize, String)> = vec![]; // lignes logiques : « \ » final = suite
    let mut join = false;
    for (i, l) in text.split('\n').enumerate() {
        let l = l.trim_matches(BLANK);
        let more = l.ends_with('\\') && (join || l.contains("=hex"));
        let l = if more { &l[..l.len() - 1] } else { l };
        match lines.last_mut() {
            Some(last) if join => last.1 += l,
            _ => lines.push((i + 1, l.into())),
        }
        join = more;
    }
    let mut ops = vec![];
    let (mut ansi, mut header) = (false, false);
    let mut key = String::new();
    for (number, l) in &lines {
        if l.is_empty() || l.starts_with(';') {
            continue;
        }
        let bad = |why: String| msg!("line {1}: {2}", number, why);
        let mut apply = |s: &str| transform(s).ok_or_else(|| bad(msg!("cancelled")));
        if !header {
            ansi = l == "REGEDIT4";
            if !ansi && l != "Windows Registry Editor Version 5.00" {
                return Err(bad(msg!("missing REGEDIT4 header")));
            }
            header = true;
            continue;
        }
        if let Some(k) = l.strip_prefix('[') {
            let k = k.strip_suffix(']').ok_or_else(|| bad(msg!("']' expected")))?;
            let (del, k) = k.strip_prefix('-').map_or((false, k), |k| (true, k));
            key = apply(k)?;
            if key.is_empty() {
                return Err(bad(msg!("empty key")));
            }
            let kind = if del { RegKind::DeleteKey } else { RegKind::CreateKey };
            ops.push(RegOp { kind, key: key.clone(), name: String::new(), value: RegValue::default() });
            if del {
                key.clear()
            }
            continue;
        }
        if key.is_empty() {
            return Err(bad(msg!("value outside of a key")));
        }
        let (name, rest) = match l.strip_prefix('@') {
            Some(r) => (String::new(), r),
            None => quoted(l).ok_or_else(|| bad(msg!("value name expected")))?,
        };
        let v = rest.trim_start_matches([' ', '\t']).strip_prefix('=').ok_or_else(|| bad(msg!("'=' expected")))?.trim_matches(BLANK);
        let name = apply(&name)?;
        let mut kind = RegKind::SetValue;
        let mut value = RegValue::default();
        if v == "-" {
            kind = RegKind::DeleteValue
        } else if v.starts_with('"') {
            let (s, _) = quoted(v).ok_or_else(|| bad(msg!("unterminated string")))?;
            value = RegValue { kind: 1, data: wide(&apply(&s)?) }
        } else if let Some(s) = v.strip_prefix("dword:") {
            // Une variable ou une question peut fournir le nombre.
            let n = parse_hex(&apply(s)?).and_then(|n| u32::try_from(n).ok()).ok_or_else(|| bad(msg!("invalid dword")))?;
            value = RegValue { kind: 4, data: n.to_le_bytes().to_vec() }
        } else if let Some(s) = v.strip_prefix("hex") {
            let (t, bytes) = s.split_once(':').ok_or_else(|| bad(msg!("':' expected")))?;
            value.kind = 3;
            if let Some(t) = t.strip_prefix('(') {
                value.kind = t.strip_suffix(')').and_then(parse_hex).ok_or_else(|| bad(msg!("invalid type")))? as u32
            }
            let bytes = bytes.trim_matches(BLANK);
            if !bytes.is_empty() {
                let p: Option<Bytes> = Pattern::parse(bytes).and_then(|p| p.0.into_iter().collect());
                value.data = p.ok_or_else(|| bad(msg!("invalid hex data")))?
            }
            if ansi && matches!(value.kind, 2 | 7) {
                // REGEDIT4 : chaînes ANSI
                value.data = wide(&TextFile::decode(&value.data).text);
                value.data.truncate(value.data.len() - 2);
            }
        } else {
            return Err(bad(msg!("unknown value type")));
        }
        ops.push(RegOp { kind, key: key.clone(), name, value });
    }
    if header { Ok(ops) } else { Err(msg!("line {1}: {2}", 1, msg!("missing REGEDIT4 header"))) }
}
