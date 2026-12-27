use app_system_base::{oneshot::wait, test_dir::TestDir, trace::silent};
use fuyu_system_base::Contract;
use fuyu_system_machine::crypto::{CryptoV1, FakeCrypto, Hmac};
use zeroize::Zeroizing;

use super::*;
use crate::{
    crypto::{CryptoService, held::Key},
    secrets::{MemoryVault, RELEASE_SPACE, Secrets},
};

fn caller(name: &str) -> Caller {
    Caller::of(&Arc::from(name))
}

fn bytes(hex: &str) -> Bytes {
    Bytes(
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect(),
    )
}

#[test]
fn sha256_and_rfc4231_case_one_work_across_piece_boundaries_and_only_for_the_owner() {
    let dir = TestDir::new("digests");
    let vault = Arc::new(MemoryVault::default());
    let crypto = Crypto::new(Secrets::new(vault, dir.path(), RELEASE_SPACE, silent())).with_reader(
        Arc::new(|_, input, offset| {
            let piece = match (input, offset) {
                (Input::Path(_), 0) => (Bytes(b"a".to_vec()), 3),
                (Input::Path(_), 1) => (Bytes(b"bc".to_vec()), 3),
                (Input::Blob(1), 0) => (Bytes(b"Hi There".to_vec()), 8),
                _ => panic!("unexpected input"),
            };
            Box::pin(async move { Ok(piece) })
        }),
    );
    let mut key = Zeroizing::new([0; 32]);
    key[..20].fill(0x0b);
    let id = crypto.book().add("a", vec![Key::Secret(key)]).unwrap()[0];
    let api = CryptoV1::proxy(CryptoV1::serve(Arc::new(CryptoService(crypto.clone()))));
    for input in [
        Input::Path("file".into()),
        Input::Bytes(Bytes(b"abc".to_vec())),
    ] {
        let answer = wait(api.hash(caller("a"), input)).unwrap();
        assert_eq!(
            answer,
            bytes("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }
    let sign = |owner| {
        wait(api.hmac(
            caller(owner),
            Hmac {
                key: id,
                data: Input::Blob(1),
            },
        ))
    };
    assert_eq!(
        sign("a").unwrap(),
        bytes("b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7")
    );
    assert!(sign("b").unwrap_err().is("gone"));
    crypto.release("a");
    assert!(sign("a").unwrap_err().is("gone"));
    assert_eq!(wait(api.random(caller("a"), 37)).unwrap().0.len(), 37);
    assert!(
        wait(api.random(caller("a"), MAX_RANDOM + 1))
            .unwrap_err()
            .is("bad-params")
    );
}

#[test]
fn fake_reads_seeded_bytes_and_forgets_the_key() {
    let fake = Arc::new(FakeCrypto::default());
    fake.all().blobs.insert(2, vec![42]);
    let api = CryptoV1::proxy(CryptoV1::serve(fake));
    let hash = |data| wait(api.hash(caller("a"), data)).unwrap();
    assert_eq!(hash(Input::Blob(2)), hash(Input::Bytes(Bytes(vec![42]))));
    let key = wait(api.make_secret(caller("a"), ())).unwrap();
    let sign = || {
        wait(api.hmac(
            caller("a"),
            Hmac {
                key,
                data: Input::Blob(2),
            },
        ))
    };
    assert_eq!(sign().unwrap().0.len(), 32);
    wait(api.forget(caller("a"), vec![key])).unwrap();
    assert!(sign().unwrap_err().is("gone"));
    assert!(wait(api.random(caller("a"), 0)).is_err());
}
