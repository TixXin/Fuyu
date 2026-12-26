use fuyu_api::decode;
use fuyu_system_net::net::Chunk;

#[test]
fn only_optional_extensions_may_be_ignored() {
    assert!(matches!(decode::<Chunk>(br#"{"type":"progress","bytes":8}"#), Ok(Chunk::Unknown(_))));
    assert!(decode::<Chunk>(br#"{"type":"progress","required":true}"#).is_err());
    assert!(decode::<Chunk>(br#"{"type":"bytes","data":2}"#).is_err());
    assert!(decode::<Chunk>(br#"{"bytes":8}"#).is_err());
}
