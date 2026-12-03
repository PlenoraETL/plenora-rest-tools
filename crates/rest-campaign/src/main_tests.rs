#[test]
fn report_rejects_duplicate_members() {
    let path = std::env::temp_dir().join(format!(
        "rest-report-duplicates-{}.json",
        std::process::id()
    ));
    std::fs::write(&path, br#"{"nested":[{"secret":1,"secret":2}]}"#).unwrap();
    let result = super::read_control_report(&path);
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        result.unwrap_err(),
        "control document contains duplicate JSON members"
    );
}
