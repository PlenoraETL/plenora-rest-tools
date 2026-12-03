use std::ffi::OsString;

use serde_json::Value;

use super::{HELP, Output, execute, panicked};

fn run(tokens: &[&str]) -> Output {
    execute(tokens.iter().map(OsString::from).collect())
}

#[test]
fn a_panic_becomes_an_internal_error_envelope() {
    let Output::Json { document, exit } = panicked(true, Some(super::Command::Capabilities)) else {
        panic!("JSON mode must answer with JSON");
    };
    assert_eq!(exit, 70);
    let value: Value = serde_json::from_str(&document).unwrap();
    assert_eq!(value["status"], "error");
    assert_eq!(value["command"], "capabilities");
    assert_eq!(value["contract"], "plenora-capabilities-v2");
    assert_eq!(value["error"]["category"], "internal");
    assert_eq!(value["error"]["code"], "INTERNAL_PANIC");
}

#[test]
fn a_caught_panic_is_reported_without_its_message() {
    let caught = std::panic::catch_unwind(|| -> Output { panic!("secret-value") })
        .unwrap_or_else(|_| panicked(true, None));
    let Output::Json { document, exit } = caught else {
        panic!("JSON mode must answer with JSON");
    };
    assert_eq!(exit, 70);
    assert!(!document.contains("secret-value"));
    let value: Value = serde_json::from_str(&document).unwrap();
    assert_eq!(value["command"], "unknown");
    assert_eq!(value["contract"], "plenora-error-v1");
}

#[test]
fn help_lists_only_the_compiled_commands() {
    assert_eq!(run(&["--help"]), Output::Help(HELP));
    for command in [
        "--version",
        "capabilities",
        "test",
        "generate",
        "enrich",
        "download",
        "upload",
    ] {
        assert!(HELP.contains(command), "{command}");
    }
}

#[test]
fn rejections_without_json_go_to_stderr_with_exit_2() {
    assert_eq!(
        run(&["test", "--input", "x"]),
        Output::Human {
            message: "this command requires --format json",
            exit: 2
        }
    );
}
