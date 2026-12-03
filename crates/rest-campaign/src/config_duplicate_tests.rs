#[test]
fn control_files_reject_duplicate_members() {
    let path = std::env::temp_dir().join(format!(
        "rest-campaign-duplicates-{}.json",
        std::process::id()
    ));
    std::fs::write(&path, br#"{"nested":[{"secret":1,"secret":2}]}"#).unwrap();
    let result = super::read_json::<serde_json::Value>(&path, "missing", "invalid");
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        result.unwrap_err().to_string(),
        "control document contains duplicate JSON members"
    );
}
