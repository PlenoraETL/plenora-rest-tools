use std::ffi::OsString;

use super::{
    ArgumentError, Command, Invocation, Operation, Rejection, Source, parse, requests_json,
};

fn args(tokens: &[&str]) -> Vec<OsString> {
    tokens.iter().map(OsString::from).collect()
}

fn rejected(tokens: &[&str]) -> Rejection {
    match parse(args(tokens)) {
        Ok(invocation) => panic!("accepted {tokens:?} as {invocation:?}"),
        Err(rejection) => rejection,
    }
}

#[test]
fn discovery_commands_parse() {
    assert_eq!(parse(args(&["--help"])), Ok(Invocation::Help));
    assert_eq!(
        parse(args(&["--version", "--format", "json"])),
        Ok(Invocation::Version)
    );
    assert_eq!(
        parse(args(&["capabilities", "--format", "json"])),
        Ok(Invocation::Capabilities)
    );
}

#[test]
fn every_operation_parses_with_flags_in_any_order() {
    for operation in Operation::ALL {
        assert_eq!(
            parse(args(&[
                operation.name(),
                "--input",
                "request.json",
                "--format",
                "json"
            ])),
            Ok(Invocation::Operation {
                operation,
                input: Source::File("request.json".to_owned()),
                config: None,
            })
        );
        assert_eq!(
            parse(args(&[
                operation.name(),
                "--format",
                "json",
                "--config",
                "engine.json",
                "--input",
                "-",
            ])),
            Ok(Invocation::Operation {
                operation,
                input: Source::Stdin,
                config: Some("engine.json".to_owned()),
            })
        );
    }
}

#[test]
fn missing_and_unknown_commands_are_rejected() {
    let missing = rejected(&[]);
    assert_eq!(missing.error, ArgumentError::MissingCommand);
    assert_eq!(missing.command, None);
    assert!(!missing.json);

    for command in ["delete", "TEST", "help", "-h", "--test", "version", ""] {
        let rejection = rejected(&[command, "--format", "json"]);
        assert_eq!(rejection.error, ArgumentError::UnknownCommand, "{command}");
        assert_eq!(rejection.command, None);
        assert!(rejection.json);
    }
}

#[test]
fn every_unknown_flag_is_rejected() {
    let cases: &[&[&str]] = &[
        &["--version", "--format", "json", "--verbose"],
        &["--version", "--input", "x", "--format", "json"],
        &["capabilities", "--config", "x", "--format", "json"],
        &["test", "--input", "x", "--format", "json", "--output", "y"],
        &["test", "--input=x", "--format", "json"],
        &["test", "--format=json", "--input", "x"],
        &["test", "-i", "x", "--format", "json"],
        &["test", "--input", "x", "--format", "json", "--help"],
        &["--help", "--format", "json"],
        &["--help", "--version"],
    ];
    for case in cases {
        assert_eq!(rejected(case).error, ArgumentError::UnknownFlag, "{case:?}");
    }
}

#[test]
fn missing_values_are_rejected() {
    let cases: &[&[&str]] = &[
        &["--version", "--format"],
        &["test", "--format", "json", "--input"],
        &["test", "--input", "--format", "json"],
        &["test", "--input", "", "--format", "json"],
        &["test", "--input", "x", "--format", "json", "--config"],
        &["test", "--input", "x", "--config", "--format", "json"],
    ];
    for case in cases {
        assert_eq!(
            rejected(case).error,
            ArgumentError::MissingValue,
            "{case:?}"
        );
    }
}

#[test]
fn extra_positionals_are_rejected() {
    let cases: &[&[&str]] = &[
        &["--help", "extra"],
        &["--version", "--format", "json", "extra"],
        &["capabilities", "extra", "--format", "json"],
        &["test", "request.json", "--format", "json"],
        &["test", "--input", "x", "--format", "json", "-"],
    ];
    for case in cases {
        assert_eq!(
            rejected(case).error,
            ArgumentError::UnexpectedArgument,
            "{case:?}"
        );
    }
}

#[test]
fn duplicate_flags_are_rejected() {
    let cases: &[&[&str]] = &[
        &["--version", "--format", "json", "--format", "json"],
        &["test", "--input", "a", "--input", "b", "--format", "json"],
        &[
            "test", "--input", "a", "--config", "b", "--config", "c", "--format", "json",
        ],
    ];
    for case in cases {
        assert_eq!(
            rejected(case).error,
            ArgumentError::DuplicateFlag,
            "{case:?}"
        );
    }
}

#[test]
fn formats_other_than_json_are_rejected() {
    for format in ["human", "JSON", "text", "yaml"] {
        let rejection = rejected(&["--version", "--format", format]);
        assert_eq!(
            rejection.error,
            ArgumentError::UnsupportedFormat,
            "{format}"
        );
        assert!(!rejection.json);
        assert_eq!(
            rejected(&["test", "--input", "x", "--format", format]).error,
            ArgumentError::UnsupportedFormat
        );
    }
    for case in [
        &["--version"][..],
        &["capabilities"][..],
        &["test", "--input", "x"][..],
    ] {
        let rejection = rejected(case);
        assert_eq!(rejection.error, ArgumentError::MissingFormat, "{case:?}");
        assert!(!rejection.json);
    }
}

#[test]
fn operations_require_an_input_and_a_config_file() {
    let missing = rejected(&["upload", "--format", "json"]);
    assert_eq!(missing.error, ArgumentError::MissingInput);
    assert_eq!(missing.command, Some(Command::Operation(Operation::Upload)));
    assert!(missing.json);
    assert_eq!(
        rejected(&["test", "--input", "-", "--config", "-", "--format", "json"]).error,
        ArgumentError::ConfigFromStdin
    );
}

#[cfg(unix)]
#[test]
fn non_unicode_arguments_are_rejected() {
    use std::os::unix::ffi::OsStringExt;
    let mut arguments = args(&["test", "--format", "json", "--input"]);
    arguments.push(OsString::from_vec(vec![0xff, 0xfe]));
    let rejection = parse(arguments).unwrap_err();
    assert_eq!(rejection.error, ArgumentError::NotUnicode);
    assert!(rejection.json);
}

#[cfg(windows)]
#[test]
fn non_unicode_arguments_are_rejected() {
    use std::os::windows::ffi::OsStringExt;
    let mut arguments = args(&["test", "--format", "json", "--input"]);
    arguments.push(OsString::from_wide(&[0xd800]));
    let rejection = parse(arguments).unwrap_err();
    assert_eq!(rejection.error, ArgumentError::NotUnicode);
    assert!(rejection.json);
}

#[test]
fn json_mode_is_detected_from_the_pair_only() {
    assert!(requests_json(&args(&["x", "--format", "json"])));
    assert!(!requests_json(&args(&["--format"])));
    assert!(!requests_json(&args(&["json", "--format"])));
    assert!(!requests_json(&args(&["--format", "JSON"])));
}

#[test]
fn messages_are_static_and_never_echo_the_argument() {
    let secret = "Bearer-s3cr3t";
    let rejection = rejected(&[secret, "--format", "json"]);
    assert!(!rejection.error.message().contains(secret));
    let rejection = rejected(&["test", secret, "--format", "json"]);
    assert!(!rejection.error.message().contains(secret));
}

#[test]
fn output_contracts_follow_the_catalog() {
    assert_eq!(
        Command::Operation(Operation::Test).output_contract(),
        "plenora-rest-execution-result-v1"
    );
    assert_eq!(
        Command::Operation(Operation::Download).output_contract(),
        "plenora-rest-file-transfer-result-v1"
    );
    assert_eq!(
        Command::Version.output_contract(),
        "plenora-rest-version-result-v1"
    );
    assert_eq!(
        Command::Capabilities.output_contract(),
        "plenora-capabilities-v2"
    );
}
