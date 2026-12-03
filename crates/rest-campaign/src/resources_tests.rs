use super::{directory_usage, status_field};

#[test]
fn status_fields_are_parsed_without_units() {
    let status = "Name:\tcampaign\nVmRSS:\t   20480 kB\nThreads:\t7\n";
    assert_eq!(status_field(status, "VmRSS:"), Some(20_480));
    assert_eq!(status_field(status, "Threads:"), Some(7));
    assert_eq!(status_field(status, "VmSwap:"), None);
}

#[test]
fn partial_files_are_counted_apart() {
    let root = std::env::temp_dir().join(format!(
        "plenora-rest-campaign-usage-{}",
        std::process::id()
    ));
    let nested = root.join("dl");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("a.bin"), b"1234").unwrap();
    std::fs::write(nested.join(".a.bin.rest-engine-1-1.part"), b"12").unwrap();
    let usage = directory_usage(&root).unwrap();
    assert_eq!(usage.files, 2);
    assert_eq!(usage.bytes, 6);
    assert_eq!(usage.partial_files, 1);
    std::fs::remove_dir_all(root).unwrap();
}
