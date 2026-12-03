use super::*;
#[test]
fn remote_time_fuzz_seeds_replay() {
    let directory =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fuzz/corpus/remote_headers");
    for entry in std::fs::read_dir(directory).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        let [selector, _, rest @ ..] = bytes.as_slice() else {
            panic!("invalid seed")
        };
        let text = std::str::from_utf8(rest).unwrap();
        match selector {
            5 => assert!(matches!(
                token_expiration(text),
                Err(EngineError::Authentication(_))
            )),
            0 => {
                let _ = parse_retry_after(text, SystemTime::UNIX_EPOCH);
            }
            3 => {
                let _ = cache_control(text);
            }
            4 => {
                let _ = stored_cookies(&[rest], "https://example.com/").unwrap();
            }
            _ => {}
        }
    }
}
