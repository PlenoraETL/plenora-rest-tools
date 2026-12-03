use serde_json::json;

use super::{parse, parse_csv, parse_xml};
use crate::{ResponseConfig, ResponseFormat};

#[test]
fn a_parse_failure_keeps_its_position_and_not_the_body() {
    let config = ResponseConfig {
        format: ResponseFormat::Json,
        ..ResponseConfig::default()
    };
    let body = b"{\n  \"token\": \"abc123\" oops\n}";
    let Err(crate::EngineError::InvalidResponse(detail)) = parse(body, &config) else {
        panic!("invalid JSON must be refused");
    };
    assert_eq!(detail.text(), "response body is not valid JSON");
    assert_eq!(detail.position(), Some((2, 21)));
    assert!(!format!("{detail:?}").contains("abc123"));

    let config = ResponseConfig {
        format: ResponseFormat::Ndjson,
        ..ResponseConfig::default()
    };
    let Err(crate::EngineError::InvalidResponse(detail)) =
        parse(b"{\"a\":1}\n{\"secret\":\"abc123\"", &config)
    else {
        panic!("invalid NDJSON must be refused");
    };
    assert_eq!(detail.position().map(|(line, _)| line), Some(2));
    assert!(!format!("{detail:?}").contains("abc123"));
}

#[test]
fn json_numbers_are_read_with_correct_rounding() {
    // Found by the response_body fuzz target: without float_roundtrip,
    // serde_json reads some decimal numbers one unit in the last place
    // off, so the value differs from the number the service sent and
    // does not survive being written and read again. The standard
    // library parser is correctly rounded and is the oracle here.
    let text = format!("-{}", "8".repeat(78));
    let expected = text.parse::<f64>().unwrap();
    for format in [ResponseFormat::Json, ResponseFormat::Ndjson] {
        let config = ResponseConfig {
            format,
            ..ResponseConfig::default()
        };
        let value = parse(format!("[{text}]").as_bytes(), &config).unwrap();
        let number = match format {
            ResponseFormat::Json => &value[0],
            _ => &value[0][0],
        };
        assert_eq!(number.as_f64().map(f64::to_bits), Some(expected.to_bits()));
        let written = serde_json::to_string(&value).unwrap();
        assert_eq!(
            parse(written.as_bytes(), &ResponseConfig::default()).ok(),
            Some(value)
        );
    }
}

#[test]
fn parses_csv_with_a_custom_delimiter() {
    let value = parse_csv(b"city;pop\nRoma;2873000\n", ";").unwrap();
    assert_eq!(value, json!([{"city": "Roma", "pop": "2873000"}]));
}

#[test]
fn parses_xml_repeated_elements_and_attributes() {
    let value = parse_xml(b"<root id=\"1\"><item>A</item><item>B</item></root>").unwrap();
    assert_eq!(value, json!({"root": {"@id": "1", "item": ["A", "B"]}}));
}

#[test]
fn xml_rejects_invalid_utf8_in_every_event() {
    for body in [
        &b"<a>\xff</a>"[..],
        b"<a><![CDATA[\xff]]></a>",
        b"<a id=\"\xff\"/>",
        b"<!--\xff--><a/>",
        b"<?probe \xff?><a/>",
    ] {
        let Err(crate::EngineError::InvalidResponse(detail)) = parse_xml(body) else {
            panic!("invalid UTF-8 must be refused");
        };
        assert_eq!(detail.text(), "XML response is not UTF-8");
    }
}

#[test]
fn xml_names_are_never_altered_or_merged_silently() {
    // Found while writing the properties of the response_body fuzz
    // target: a name that was not UTF-8 was read with replacement
    // characters, and attributes differing only by prefix overwrote each
    // other.
    let Err(crate::EngineError::InvalidResponse(detail)) = parse_xml(b"<a\xff>1</a\xff>") else {
        panic!("a name that is not UTF-8 must be refused");
    };
    assert_eq!(detail.text(), "XML response is not UTF-8");
    let Err(crate::EngineError::InvalidResponse(detail)) = parse_xml(b"<a x:id=\"1\" y:id=\"2\"/>")
    else {
        panic!("colliding attributes must be refused");
    };
    assert_eq!(
        detail.text(),
        "XML attributes collide once namespace prefixes are removed"
    );
    assert_eq!(
        parse_xml(b"<p:a xmlns:p=\"u\" p:id=\"1\"/>").unwrap(),
        json!({"a": {"@p": "u", "@id": "1"}})
    );
}

#[test]
fn xml_names_that_collide_with_the_json_shape_are_refused() {
    // Found by the response_body fuzz target: the reader accepts any
    // bytes as a name, so `<@id>` produced a key that reads as an
    // attribute, `<x:#text>` one that reads as text, and `<a:>` an
    // empty key.
    for body in [
        &b"<a><@id><b/></@id></a>"[..],
        b"<a><x:#text>1</x:#text></a>",
        b"<a:>1</a:>",
        b"<a 1x=\"1\"/>",
    ] {
        let Err(crate::EngineError::InvalidResponse(detail)) = parse_xml(body) else {
            panic!("a name outside the XML grammar must be refused");
        };
        assert_eq!(detail.text(), "XML contains an invalid name");
    }
    assert_eq!(
        parse_xml("<città x-y.z=\"1\"><_b/></città>".as_bytes()).unwrap(),
        json!({"città": {"@x-y.z": "1", "_b": ""}})
    );
}

#[test]
fn xml_content_outside_the_root_is_refused() {
    // Found while writing the properties of the response_body fuzz
    // target: text, references, and CDATA outside the root element were
    // dropped and the document accepted.
    for body in [
        &b"<a/>junk"[..],
        b"junk<a/>",
        b"<a>1</a>&amp;",
        b"<a/><![CDATA[ ]]>",
    ] {
        let Err(crate::EngineError::InvalidResponse(detail)) = parse_xml(body) else {
            panic!("content outside the root must be refused");
        };
        assert_eq!(detail.text(), "XML has content outside the root element");
    }
    // The whitespace XML allows around the root is still accepted.
    assert_eq!(
        parse_xml(b"<?xml version=\"1.0\"?>\r\n<a>1</a>\n\t ").unwrap(),
        json!({"a": "1"})
    );
}

#[test]
fn xml_text_keeps_the_spaces_around_references() {
    // Found by the property test of the XML writer: each piece of text
    // between references was trimmed on its own.
    assert_eq!(
        parse_xml(b"<a>Fish &amp; Chips</a>").unwrap(),
        json!({"a": "Fish & Chips"})
    );
    assert_eq!(
        parse_xml(b"<a> 1 &#x3C; 2 </a>").unwrap(),
        json!({"a": "1 < 2"})
    );
    // Mixed content keeps the text as written, trimmed only at the ends.
    assert_eq!(
        parse_xml(b"<a id=\"1\"> x <b/> y </a>").unwrap(),
        json!({"a": {"@id": "1", "b": "", "#text": "x  y"}})
    );
    assert_eq!(
        parse_xml(b"<a>\n  <b>1</b>\n  <b>2</b>\n</a>").unwrap(),
        json!({"a": {"b": ["1", "2"]}})
    );
}

#[test]
fn parses_ndjson_and_binary_without_losing_bytes() {
    let ndjson = ResponseConfig {
        format: ResponseFormat::Ndjson,
        ..ResponseConfig::default()
    };
    assert_eq!(
        parse(b"{\"id\":1}\n\n{\"id\":2}\n", &ndjson).unwrap(),
        json!([{"id": 1}, {"id": 2}])
    );

    let binary = ResponseConfig {
        format: ResponseFormat::Binary,
        ..ResponseConfig::default()
    };
    assert_eq!(
        parse(&[0, 255, 1], &binary).unwrap(),
        json!({"data_base64": "AP8B", "size": 3})
    );
}

#[test]
fn xml_names_follow_the_namespace_name_grammar() {
    for refused in [
        "<1:a/>",
        "<a:1b/>",
        "<a:b:c/>",
        "<r \u{b7}x=\"1\"/>",
        "<\u{b7}a/>",
        "<\u{2030}/>",
        "<-a/>",
    ] {
        assert!(parse_xml(refused.as_bytes()).is_err(), "{refused}");
    }
    for (accepted, key) in [
        ("<x:a/>", "a"),
        ("<caf\u{e9}/>", "caf\u{e9}"),
        ("<a\u{b7}b/>", "a\u{b7}b"),
        ("<_a.b-c/>", "_a.b-c"),
    ] {
        let value = parse_xml(accepted.as_bytes()).unwrap();
        assert!(value.get(key).is_some(), "{accepted}: {value}");
    }
}
