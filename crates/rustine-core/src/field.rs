//! Chaque structure du modèle décrit ses champs une seule fois, avec `model!` ; le binaire embarqué dans les patchs
//! et le JSON des projets en découlent.

use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use serde_json::{Map, Value};

/// Lecture bornée : après un dépassement, `ok` reste faux et tout vaut zéro.
pub struct Reader<'a> {
    data: &'a [u8],
    pub ok: bool,
    pub version: u32,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, ok: true, version: u32::MAX }
    }
    pub fn take(&mut self, n: u64) -> &'a [u8] {
        if !self.ok || (self.data.len() as u64) < n {
            self.ok = false;
            return &[];
        }
        let (head, tail) = self.data.split_at(n as usize);
        self.data = tail;
        head
    }
    pub fn num(&mut self, n: usize) -> u64 {
        self.take(n as u64).iter().rev().fold(0, |v, &b| v << 8 | u64::from(b))
    }
    pub fn finished(&self) -> bool {
        self.ok && self.data.is_empty()
    }
}

pub trait Field: Clone {
    fn write(&self, out: &mut Vec<u8>);
    fn read(r: &mut Reader) -> Self;
    fn to_json(&self) -> Value;
    /// Un champ absent ou d'un autre type garde sa valeur.
    fn set_json(&mut self, v: &Value);
}

/// Éléments de liste : tout sauf `u8`, car une suite d'octets a sa propre écriture.
pub trait Element: Field + Default {}

pub fn integer(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9e18).map(|f| f as i64))
}

macro_rules! numbers {
    ($($t:ty),*) => {$(
        impl Field for $t {
            fn write(&self, out: &mut Vec<u8>) { out.extend_from_slice(&self.to_le_bytes()) }
            fn read(r: &mut Reader) -> Self { r.num(size_of::<$t>()) as $t }
            fn to_json(&self) -> Value { i64::from(*self).into() }
            fn set_json(&mut self, v: &Value) { if let Some(n) = integer(v) { *self = n as $t } }
        }
    )*};
}
numbers!(u8, u32, i32);

impl Field for u64 {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes())
    }
    fn read(r: &mut Reader) -> Self {
        r.num(8)
    }
    fn to_json(&self) -> Value {
        format!("0x{self:x}").into() // un nombre JSON perdrait des bits
    }
    fn set_json(&mut self, v: &Value) {
        if let Some(n) = v.as_str().and_then(crate::binary::parse_hex) {
            *self = n
        }
    }
}

impl Field for bool {
    fn write(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self))
    }
    fn read(r: &mut Reader) -> Self {
        r.num(1) != 0
    }
    fn to_json(&self) -> Value {
        (*self).into()
    }
    fn set_json(&mut self, v: &Value) {
        *self = v.as_bool().unwrap_or(*self)
    }
}

fn write_slice(b: &[u8], out: &mut Vec<u8>) {
    (b.len() as u64).write(out);
    out.extend_from_slice(b);
}

impl Field for String {
    fn write(&self, out: &mut Vec<u8>) {
        write_slice(self.as_bytes(), out)
    }
    fn read(r: &mut Reader) -> Self {
        let n = r.num(8);
        String::from_utf8_lossy(r.take(n)).into_owned()
    }
    fn to_json(&self) -> Value {
        self.as_str().into()
    }
    fn set_json(&mut self, v: &Value) {
        if let Some(s) = v.as_str() {
            *self = s.into()
        }
    }
}
impl Element for String {}

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent).with_decode_allow_trailing_bits(true),
);

impl Field for Vec<u8> {
    fn write(&self, out: &mut Vec<u8>) {
        write_slice(self, out)
    }
    fn read(r: &mut Reader) -> Self {
        let n = r.num(8);
        r.take(n).to_vec()
    }
    fn to_json(&self) -> Value {
        BASE64.encode(self).into()
    }
    fn set_json(&mut self, v: &Value) {
        let mut s = v.as_str().unwrap_or("").to_string();
        s.retain(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/');
        *self = BASE64.decode(s).unwrap_or_default();
    }
}

impl<T: Element> Field for Vec<T> {
    fn write(&self, out: &mut Vec<u8>) {
        (self.len() as u64).write(out);
        self.iter().for_each(|x| x.write(out));
    }
    fn read(r: &mut Reader) -> Self {
        let n = r.num(8);
        let mut v = Vec::new();
        for _ in 0..n {
            v.push(T::read(r));
            if !r.ok {
                break;
            }
        }
        v
    }
    fn to_json(&self) -> Value {
        self.iter().map(Field::to_json).collect()
    }
    fn set_json(&mut self, v: &Value) {
        self.clear();
        for j in v.as_array().into_iter().flatten() {
            let mut x = T::default();
            x.set_json(j);
            self.push(x);
        }
    }
}

pub fn set_member<T: Field>(o: &Map<String, Value>, key: &str, v: &mut T) {
    if let Some(j) = o.get(key) {
        v.set_json(j)
    }
}

/// `champ: Type = défaut, "cléJson" [since version du format];`
macro_rules! model {
    ($($(#[$m:meta])* pub struct $name:ident { $($(#[$fm:meta])* $f:ident: $t:ty = $d:expr, $key:literal $(since $since:literal)?;)* })*) => {$(
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name { $($(#[$fm])* pub $f: $t,)* }

        impl Default for $name {
            fn default() -> Self { Self { $($f: $d,)* } }
        }
        impl $crate::field::Field for $name {
            fn write(&self, out: &mut Vec<u8>) { $(self.$f.write(out);)* }
            fn read(r: &mut $crate::field::Reader) -> Self {
                let mut v = Self::default();
                $(if r.version >= 1 $(.max($since))? { v.$f = $crate::field::Field::read(r); })*
                v
            }
            fn to_json(&self) -> serde_json::Value {
                let mut o = serde_json::Map::new();
                $(o.insert($key.into(), self.$f.to_json());)*
                o.into()
            }
            fn set_json(&mut self, v: &serde_json::Value) {
                if let Some(o) = v.as_object() { $($crate::field::set_member(o, $key, &mut self.$f);)* }
            }
        }
        impl $crate::field::Element for $name {}
    )*};
}

/// Énumération enregistrée par numéro : n'ajouter qu'à la fin. Un numéro inconnu donne la première valeur.
macro_rules! wire_enum {
    ($($(#[$m:meta])* pub enum $name:ident { $first:ident $(, $v:ident)* $(,)? })*) => {$(
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u32)]
        pub enum $name { #[default] $first $(, $v)* }

        impl $name {
            pub const ALL: &'static [Self] = &[Self::$first $(, Self::$v)*];
            pub fn from_index(i: usize) -> Self { Self::ALL.get(i).copied().unwrap_or_default() }
        }
        impl $crate::field::Field for $name {
            fn write(&self, out: &mut Vec<u8>) { (*self as u32).write(out) }
            fn read(r: &mut $crate::field::Reader) -> Self { Self::from_index(r.num(4) as usize) }
            fn to_json(&self) -> serde_json::Value { (*self as u32).into() }
            fn set_json(&mut self, v: &serde_json::Value) {
                if let Some(i) = $crate::field::integer(v) { *self = Self::from_index(usize::try_from(i).unwrap_or(usize::MAX)) }
            }
        }
    )*};
}
