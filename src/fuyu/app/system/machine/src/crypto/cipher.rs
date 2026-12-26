use app_system_base::{Error, Result};
use aws_lc_rs::{
    aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    agreement::{self, ECDH_P256, UnparsedPublicKey},
    encoding::{AsBigEndian, EcPrivateKeyBin},
    hkdf, rand,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair},
};
use fuyu_system_machine::crypto::PUBLIC_LENGTH;
use zeroize::Zeroizing;

pub(super) const SECRET_LENGTH: usize = 32;

const KEY_LENGTH: usize = 32;
const UNCOMPRESSED: u8 = 4;

pub(super) struct Private {
    key: agreement::PrivateKey,
    public: Vec<u8>,
}

impl Private {
    pub fn new() -> Result<Self> {
        let key = agreement::PrivateKey::generate(&ECDH_P256);
        Self::of(key.map_err(|_| Error::failed("no key could be made"))?)
    }

    pub fn read(secret: &[u8]) -> Option<Self> {
        let key = agreement::PrivateKey::from_private_key(&ECDH_P256, secret).ok()?;
        Self::of(key).ok()
    }

    fn of(key: agreement::PrivateKey) -> Result<Self> {
        let public = key.compute_public_key();
        let public = public.map_err(|_| Error::failed("the key has no public half"))?;
        let public = public.as_ref().to_vec();
        Ok(Self { key, public })
    }

    pub fn public(&self) -> &[u8] {
        &self.public
    }

    pub fn secret(&self) -> Result<Zeroizing<Vec<u8>>> {
        let secret: EcPrivateKeyBin = self
            .key
            .as_be_bytes()
            .map_err(|_| Error::failed("the key could not be written down"))?;
        Ok(Zeroizing::new(secret.as_ref().to_vec()))
    }

    pub fn agree(&self, peer: &[u8], into: &mut Vec<u8>) -> Result<()> {
        if peer.len() != PUBLIC_LENGTH || peer[0] != UNCOMPRESSED {
            return Err(not_public());
        }
        let peer = UnparsedPublicKey::new(&ECDH_P256, peer);
        agreement::agree(&self.key, peer, not_public(), |shared| {
            into.extend_from_slice(shared);
            Ok(())
        })
    }

    pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>> {
        let secret = self.secret()?;
        let failed = || Error::failed("the message could not be signed");
        let pair = EcdsaKeyPair::from_private_key_and_public_key(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            &secret,
            &self.public,
        );
        let signed = pair
            .map_err(|_| failed())?
            .sign(&rand::SystemRandom::new(), message);
        Ok(signed.map_err(|_| failed())?.as_ref().to_vec())
    }
}

fn not_public() -> Error {
    Error::invalid("that is not a P-256 public key")
}

struct Length(usize);

impl hkdf::KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

pub(super) fn derive(
    material: &[u8],
    salt: &[u8],
    info: &[u8],
    count: usize,
) -> Result<Vec<LessSafeKey>> {
    let failed = || Error::failed("the keys could not be derived");
    let mut out = Zeroizing::new(vec![0; count * KEY_LENGTH]);
    hkdf::Salt::new(hkdf::HKDF_SHA256, salt)
        .extract(material)
        .expand(&[info], Length(out.len()))
        .and_then(|okm| okm.fill(&mut out))
        .map_err(|_| failed())?;
    out.chunks(KEY_LENGTH)
        .map(|key| UnboundKey::new(&AES_256_GCM, key).map(LessSafeKey::new))
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| failed())
}

pub(super) fn random_iv() -> Result<[u8; 12]> {
    let mut iv = [0; 12];
    rand::fill(&mut iv).map_err(|_| Error::failed("the system gave no random bytes"))?;
    Ok(iv)
}

pub(super) fn seal(
    key: &LessSafeKey,
    iv: [u8; 12],
    bound: &str,
    plain: Vec<u8>,
) -> Result<Vec<u8>> {
    let mut data = plain;
    let nonce = Nonce::assume_unique_for_key(iv);
    key.seal_in_place_append_tag(nonce, Aad::from(bound.as_bytes()), &mut data)
        .map_err(|_| Error::failed("the text could not be sealed"))?;
    Ok(data)
}

pub(super) fn open(key: &LessSafeKey, iv: &[u8], bound: &str, data: Vec<u8>) -> Option<Vec<u8>> {
    let mut data = data;
    let nonce = Nonce::try_assume_unique_for_key(iv).ok()?;
    let length = key
        .open_in_place(nonce, Aad::from(bound.as_bytes()), &mut data)
        .ok()?
        .len();
    data.truncate(length);
    Some(data)
}
