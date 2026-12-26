use image_host::s3::{
    SignInput, SigningKeys, amz_date, encode_key, encode_segment, error_code_of, sha256_hex,
    sign_request,
};
use image_host::upload::TEST_PNG;

#[test]
fn signs_requests_exactly_like_aws_sigv4_put_object_example() {
    let encoded_path = format!("/{}", encode_key("test$file.text"));
    assert_eq!(encoded_path, "/test%24file.text");

    let payload_hash = sha256_hex(b"Welcome to Amazon S3.");
    assert_eq!(
        payload_hash,
        "44ce7dd67c959e0d3524ffac1771dfbba87d2b6b4b4e99e42034a8b803f8b072"
    );

    let keys = SigningKeys {
        access_key_id: "AKIAIOSFODNN7EXAMPLE".to_owned(),
        secret_access_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_owned(),
    };
    let headers = sign_request(&SignInput {
        method: "PUT",
        host: "examplebucket.s3.amazonaws.com",
        path: &encoded_path,
        query: &[],
        headers: vec![
            ("Date".to_owned(), "Fri, 24 May 2013 00:00:00 GMT".to_owned()),
            ("x-amz-storage-class".to_owned(), "REDUCED_REDUNDANCY".to_owned()),
        ],
        payload_hash: &payload_hash,
        keys: &keys,
        region: "us-east-1",
        now_ms: 1_369_353_600_000,
        service: "s3",
    });

    assert_eq!(amz_date(1_369_353_600_000), "20130524T000000Z");
    assert_eq!(
        headers.get("x-amz-content-sha256").map(String::as_str),
        Some("44ce7dd67c959e0d3524ffac1771dfbba87d2b6b4b4e99e42034a8b803f8b072")
    );
    assert_eq!(
        headers.get("authorization").map(String::as_str),
        Some(
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, SignedHeaders=date;host;x-amz-content-sha256;x-amz-date;x-amz-storage-class, Signature=98ad721746da40c64f1a55b78f14c238d841ea1380cd77a1b5971af0ece108bd"
        )
    );
    assert!(!headers.contains_key("host"));
}

#[test]
fn signing_keys_debug_never_prints_values() {
    let keys = SigningKeys {
        access_key_id: "AKIASECRETID".to_owned(),
        secret_access_key: "super-secret-value".to_owned(),
    };
    let debug = format!("{keys:?}");
    assert!(!debug.contains("AKIASECRETID"));
    assert!(!debug.contains("super-secret-value"));
}

#[test]
fn percent_encoding_escapes_rfc3986_reserved_and_utf8_and_keeps_slashes() {
    assert_eq!(encode_segment("a-b_c.d~1"), "a-b_c.d~1");
    assert_eq!(encode_segment("!'()*"), "%21%27%28%29%2A");
    assert_eq!(encode_key("x/截图 1.png"), "x/%E6%88%AA%E5%9B%BE%201.png");
}

#[test]
fn parses_s3_error_code_safely() {
    assert_eq!(
        error_code_of("<Error><Code>RequestTimeTooSkewed</Code><Message>clock</Message></Error>"),
        Some("RequestTimeTooSkewed".to_owned())
    );
    assert_eq!(error_code_of("<Error><Code> NoSuchBucket </Code></Error>"), Some("NoSuchBucket".to_owned()));
    assert_eq!(error_code_of("<Error><Code></Code></Error>"), None);
    let long = format!("<Error><Code>{}</Code></Error>", "A".repeat(81));
    assert_eq!(error_code_of(&long), None);
    assert_eq!(error_code_of("plain text error"), None);
}

#[test]
fn test_png_has_valid_png_signature_and_end_chunk() {
    assert_eq!(TEST_PNG.len(), 70);
    assert_eq!(&TEST_PNG[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    assert_eq!(&TEST_PNG[TEST_PNG.len() - 8..], &[b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]);
}
