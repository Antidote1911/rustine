//! Protection d'un patch : signature Ed25519 du fichier entier, et chiffrement de son script.
//!
//! La signature refuse toute modification. Le chiffrement n'est qu'un voile : la clé est dans le fichier, mais ni une
//! lecture statique ni une copie partielle ne montrent le script. Même format que Nopi.

use crate::Bytes;
use crate::payload::SIGNATURE_SIZE;
use blake2::digest::consts::U32;
use blake2::{Blake2b, Digest};
use chacha20::ChaCha20;
use chacha20::cipher::{KeyIvInit, StreamCipher};
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};

pub type Key = [u8; 32];

/// Place de la clé publique dans le modèle. Ne doit y figurer qu'une fois : `is_signed` n'en compare que le hachage.
pub const SLOT: Key = *b"NOPI-Ed25519-public-key-slot-v1\0";
const EMPTY: u64 = fingerprint(&SLOT);

const fn fingerprint(k: &Key) -> u64 {
    let (mut h, mut i) = (0xCBF2_9CE4_8422_2325u64, 0);
    while i < k.len() {
        h = (h ^ k[i] as u64).wrapping_mul(0x100_0000_01B3);
        i += 1
    }
    h
}

/// Une clé a remplacé l'emplacement du modèle.
pub fn is_signed(key: &Key) -> bool {
    fingerprint(key) != EMPTY
}

fn keystream(key: &Key, size: usize) -> Bytes {
    let mut k = vec![0; size];
    let secret = Blake2b::<U32>::digest(key);
    // Une clé par fichier : un nonce fixe suffit.
    ChaCha20::new(&secret, &Default::default()).apply_keystream(&mut k);
    k
}

/// Chaque octet dépend de tous les précédents, en clair.
fn transform(key: &Key, data: &mut [u8], decrypt: bool) {
    let mut state = 0x811C_9DC5u32;
    let stream = keystream(key, data.len());
    for (i, (d, k)) in data.iter_mut().zip(stream).enumerate() {
        let mask = (i.wrapping_mul(0x3D).wrapping_add(0xA5).wrapping_add((i >> 3).wrapping_mul(0x11))) as u8;
        let out = *d ^ k ^ mask ^ state.to_le_bytes().iter().fold(0, |a, b| a ^ b);
        let plain = if decrypt { out } else { *d };
        state = state.wrapping_mul(0x0100_0193) ^ u32::from(plain) ^ (i as u32).wrapping_mul(0x9E37_79B1);
        *d = out
    }
}
pub fn encrypt(key: &Key, data: &mut [u8]) {
    transform(key, data, false)
}
pub fn decrypt(key: &Key, data: &mut [u8]) {
    transform(key, data, true)
}

/// Le fichier sans sa signature, si elle est valable.
pub fn verified<'a>(key: &Key, file: &'a [u8]) -> Option<&'a [u8]> {
    let (message, signature) = file.split_last_chunk::<SIGNATURE_SIZE>()?;
    let key = VerifyingKey::from_bytes(key).ok()?;
    key.verify_strict(message, &Signature::from_bytes(signature)).ok()?;
    Some(message)
}

/// Clé à usage unique ; la partie secrète est effacée avec cette valeur.
pub struct Signer(SigningKey);
impl Signer {
    /// Place une nouvelle clé publique dans le modèle. `None` : modèle inconnu, ou pas de hasard.
    pub fn prepare(stub: &mut [u8]) -> Option<Self> {
        let mut places = memchr::memmem::find_iter(stub, &SLOT);
        let at = places.next()?;
        if places.next().is_some() {
            return None;
        }
        let mut secret = Key::default();
        getrandom::fill(&mut secret).ok()?;
        let signer = Self(SigningKey::from_bytes(&secret));
        stub[at..at + SLOT.len()].copy_from_slice(&signer.public());
        Some(signer)
    }
    pub fn public(&self) -> Key {
        self.0.verifying_key().to_bytes()
    }
    pub fn sign(&self, file: &mut Bytes) {
        let signature = self.0.sign(file);
        file.extend(signature.to_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        assert!(!is_signed(&SLOT));
        let mut stub = [b"modele".as_slice(), &SLOT, b"fin"].concat();
        assert!(Signer::prepare(&mut [stub.clone(), SLOT.to_vec()].concat()).is_none());
        let s = Signer::prepare(&mut stub).unwrap();
        assert!(is_signed(&s.public()) && stub[6..38] == s.public());
        let text: Bytes = (0..3000).map(|i| (i / 7) as u8).collect();
        let mut d = text.clone();
        encrypt(&s.public(), &mut d);
        assert_ne!(d, text);
        decrypt(&s.public(), &mut d);
        assert_eq!(d, text);
        s.sign(&mut d);
        assert_eq!(verified(&s.public(), &d), Some(&*text));
        for at in [0, 1500, 3000, 3063] {
            let mut bad = d.clone();
            bad[at] ^= 1;
            assert!(verified(&s.public(), &bad).is_none())
        }
    }
}
