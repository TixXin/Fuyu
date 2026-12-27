use super::*;

#[test]
fn there_are_limits() {
    let bench = bench();
    let ours = bench.crypto.make(PHONE).unwrap();
    let mut many = agree(ours.key, &ours, &[Use::Once; MAX_PARTS + 1]);
    assert_eq!(code(bench.crypto.agree(PHONE, &many)), "bad-params");
    many.keys.clear();
    assert_eq!(code(bench.crypto.agree(PHONE, &many)), "bad-params");
    many.keys.push(Use::Once);
    many.with.clear();
    assert_eq!(code(bench.crypto.agree(PHONE, &many)), "bad-params");
    let (send, _) = bench.two_ends();
    let large = Seal::new().with_key(send).with_data(Bytes(vec![0; MAX_DATA + 1])).with_bound(bound());
    assert_eq!(code(bench.crypto.seal(PHONE, large)), "bad-params");
    assert_eq!(bench.sealed(send, "x").seq, 0);
    while bench.crypto.count(PHONE) < MAX_KEYS - 1 {
        bench.crypto.make(PHONE).unwrap();
    }
    let two = agree(ours.key, &ours, &[Use::Once, Use::Once]);
    assert_eq!(code(bench.crypto.agree(PHONE, &two)), "busy");
    bench.crypto.make(PHONE).unwrap();
    assert_eq!(code(bench.crypto.make(PHONE)), "busy");
    assert!(bench.crypto.make(SPY).is_ok());
}

#[test]
fn the_service_goes_by_the_plugin_that_calls_and_refuses_a_call_from_nobody() {
    let bench = bench();
    let service = CryptoService(bench.crypto.clone());
    let caller = Caller::of(&Arc::from(PHONE));
    let load = Load::new().with_name("identity".into()).with_create(true);
    let made = oneshot::wait(service.load(caller.clone(), load.clone()))
        .unwrap()
        .unwrap();
    let keep = Keep::new().with_key(made.key).with_name("copy".into());
    oneshot::wait(service.keep(caller.clone(), keep)).unwrap();
    assert_eq!(bench.crypto.count(PHONE), 1);
    oneshot::wait(service.forget(caller, vec![made.key])).unwrap();
    assert_eq!(bench.crypto.count(PHONE), 0);
    for failed in [
        oneshot::wait(service.load(Caller::default(), load)).map(drop),
        oneshot::wait(service.make(Caller::default(), ())).map(drop),
    ] {
        assert_eq!(code(failed), "bad-params");
    }
}
