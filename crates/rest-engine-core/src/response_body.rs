use std::collections::BTreeSet;

use crate::error::ErrorDetail;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use quick_xml::{Reader, XmlVersion, escape::resolve_predefined_entity, events::Event};
use serde_json::{Map, Value, json};

use crate::{EngineError, ResponseConfig, ResponseFormat};

pub(crate) fn parse(body: &[u8], config: &ResponseConfig) -> Result<Value, EngineError> {
    match config.format {
        // Only where the parser stopped is kept: serde's message can quote
        // the body it was reading.
        ResponseFormat::Json => serde_json::from_slice(body).map_err(|error| {
            EngineError::InvalidResponse(ErrorDetail::at(
                "response body is not valid JSON",
                error.line(),
                error.column(),
            ))
        }),
        ResponseFormat::Csv => parse_csv(body, &config.delimiter),
        ResponseFormat::Xml => parse_xml(body),
        ResponseFormat::Ndjson => parse_ndjson(body),
        ResponseFormat::Text => String::from_utf8(body.to_vec())
            .map(Value::String)
            .map_err(|_| {
                EngineError::InvalidResponse(ErrorDetail::from("response body is not valid UTF-8"))
            }),
        ResponseFormat::Binary => Ok(json!({
            "data_base64": STANDARD.encode(body),
            "size": body.len(),
        })),
    }
}

fn parse_ndjson(body: &[u8]) -> Result<Value, EngineError> {
    let text = std::str::from_utf8(body).map_err(|_| {
        EngineError::InvalidResponse(ErrorDetail::from("NDJSON response is not valid UTF-8"))
    })?;
    let mut values = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value = serde_json::from_str(line).map_err(|error| {
            EngineError::InvalidResponse(ErrorDetail::at(
                "NDJSON line is not valid JSON",
                index + 1,
                error.column(),
            ))
        })?;
        values.push(value);
    }
    Ok(Value::Array(values))
}

/// The line where the CSV reader stopped, never its message, which can quote
/// the field it was reading.
fn csv_detail(text: &'static str, error: &csv::Error) -> ErrorDetail {
    match error.position() {
        Some(position) => ErrorDetail::at(
            text,
            usize::try_from(position.line()).unwrap_or(usize::MAX),
            0,
        ),
        None => ErrorDetail::from(text),
    }
}

fn parse_csv(body: &[u8], delimiter: &str) -> Result<Value, EngineError> {
    let &[delimiter] = delimiter.as_bytes() else {
        return Err(EngineError::InvalidInput(ErrorDetail::from(
            "CSV delimiter must be one ASCII byte",
        )));
    };
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .from_reader(body);
    let headers = reader
        .headers()
        .map_err(|error| EngineError::InvalidResponse(csv_detail("invalid CSV header", &error)))?
        .clone();
    if headers.iter().any(str::is_empty)
        || headers.iter().collect::<BTreeSet<_>>().len() != headers.len()
    {
        return Err(EngineError::InvalidResponse(ErrorDetail::from(
            "CSV response has missing or duplicate headers",
        )));
    }
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record
            .map_err(|error| EngineError::InvalidResponse(csv_detail("invalid CSV row", &error)))?;
        if record.len() != headers.len() {
            return Err(EngineError::InvalidResponse(ErrorDetail::from(
                "CSV row has a different width than its header",
            )));
        }
        rows.push(Value::Object(
            headers
                .iter()
                .zip(record.iter())
                .map(|(key, value)| (key.to_owned(), Value::String(value.to_owned())))
                .collect(),
        ));
    }
    Ok(Value::Array(rows))
}

struct XmlNode {
    name: String,
    content: Map<String, Value>,
    text: String,
}

fn parse_xml(body: &[u8]) -> Result<Value, EngineError> {
    // The reader does not trim text events: it reports every `&...;` as an
    // event of its own, so trimming each piece dropped the spaces around a
    // reference (`Fish &amp; Chips` read as `Fish&Chips`). The text of an
    // element is trimmed once, whole, when the element is attached.
    let body = std::str::from_utf8(body).map_err(|_| {
        EngineError::InvalidResponse(ErrorDetail::from("XML response is not UTF-8"))
    })?;
    let mut reader = Reader::from_str(body);
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut root: Option<(String, Value)> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => {
                if stack.len() >= 128 {
                    return Err(EngineError::InvalidResponse(ErrorDetail::from(
                        "XML nesting exceeds the supported limit",
                    )));
                }
                stack.push(xml_node(&event)?);
            }
            Ok(Event::Empty(event)) => {
                let node = xml_node(&event)?;
                attach_xml_node(&mut stack, &mut root, node)?;
            }
            Ok(Event::Text(event)) => {
                let text = event.as_ref();
                match stack.last_mut() {
                    Some(node) => node.text.push_str(text),
                    // Only the whitespace XML allows around the root element.
                    None if text
                        .chars()
                        .all(|character| matches!(character, ' ' | '\t' | '\r' | '\n')) => {}
                    None => return Err(xml_content_outside_root()),
                }
            }
            Ok(Event::CData(event)) => {
                let text = event.as_ref();
                let Some(node) = stack.last_mut() else {
                    return Err(xml_content_outside_root());
                };
                node.text.push_str(text);
            }
            Ok(Event::End(event)) => {
                let node = stack.pop().ok_or_else(|| {
                    EngineError::InvalidResponse(ErrorDetail::from(
                        "XML has an unexpected closing tag",
                    ))
                })?;
                if xml_name(event.name().as_ref())? != node.name {
                    return Err(EngineError::InvalidResponse(ErrorDetail::from(
                        "XML closing tag does not match",
                    )));
                }
                attach_xml_node(&mut stack, &mut root, node)?;
            }
            // The reader reports every `&...;` in character data as its own
            // event. The five predefined entities and numeric character
            // references are part of well-formed XML and every real payload
            // uses them, so they are resolved here; anything else would need a
            // DTD, which stays refused.
            Ok(Event::GeneralRef(event)) => {
                let resolved = match event.resolve_char_ref() {
                    Ok(Some(character)) => String::from(character),
                    Ok(None) => {
                        let name = event.as_ref();
                        resolve_predefined_entity(name)
                            .ok_or_else(|| {
                                EngineError::InvalidResponse(ErrorDetail::from(
                                    "XML DTDs and entity references are not allowed",
                                ))
                            })?
                            .to_owned()
                    }
                    Err(_) => {
                        return Err(EngineError::InvalidResponse(ErrorDetail::from(
                            "XML contains an invalid character reference",
                        )));
                    }
                };
                let Some(node) = stack.last_mut() else {
                    return Err(xml_content_outside_root());
                };
                node.text.push_str(&resolved);
            }
            Ok(Event::DocType(_)) => {
                return Err(EngineError::InvalidResponse(ErrorDetail::from(
                    "XML DTDs and entity references are not allowed",
                )));
            }
            Ok(Event::Eof) => break,
            Ok(Event::Decl(_) | Event::PI(_) | Event::Comment(_)) => {}
            Err(_) => {
                return Err(EngineError::InvalidResponse(ErrorDetail::from(
                    "response body is not valid XML",
                )));
            }
        }
    }
    if !stack.is_empty() {
        return Err(EngineError::InvalidResponse(ErrorDetail::from(
            "XML contains unclosed elements",
        )));
    }
    let (name, value) = root
        .ok_or_else(|| EngineError::InvalidResponse(ErrorDetail::from("XML response is empty")))?;
    Ok(Value::Object(Map::from_iter([(name, value)])))
}

/// Character data outside the root element (`<a/>junk`, `junk<a/>`, a
/// reference or CDATA after the root) makes the document not well formed. It
/// used to be dropped, so a truncated or concatenated payload was accepted as
/// if it were only its root element.
fn xml_content_outside_root() -> EngineError {
    EngineError::InvalidResponse(ErrorDetail::from(
        "XML has content outside the root element",
    ))
}

fn xml_node(event: &quick_xml::events::BytesStart<'_>) -> Result<XmlNode, EngineError> {
    let mut content = Map::new();
    for attribute in event.attributes().with_checks(true) {
        let attribute = attribute.map_err(|_| {
            EngineError::InvalidResponse(ErrorDetail::from("XML contains an invalid attribute"))
        })?;
        let key = format!("@{}", xml_name(attribute.key.as_ref())?);
        // Attribute values are normalized as XML 1.0 requires. Absent an XML
        // declaration the specification assumes 1.0, and the 1.1 specific
        // newline forms are deliberately not honoured for remote payloads.
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|_| {
                EngineError::InvalidResponse(ErrorDetail::from(
                    "XML contains an invalid attribute value",
                ))
            })?;
        // Two attributes that differ only by their namespace prefix (`x:id`,
        // `y:id`) map to the same key; keeping the last one dropped the other
        // value without a trace.
        if content
            .insert(key, Value::String(value.into_owned()))
            .is_some()
        {
            return Err(EngineError::InvalidResponse(ErrorDetail::from(
                "XML attributes collide once namespace prefixes are removed",
            )));
        }
    }
    Ok(XmlNode {
        name: xml_name(event.name().as_ref())?,
        content,
        text: String::new(),
    })
}

fn attach_xml_node(
    stack: &mut [XmlNode],
    root: &mut Option<(String, Value)>,
    mut node: XmlNode,
) -> Result<(), EngineError> {
    let text = node.text.trim();
    let value = if node.content.is_empty() {
        Value::String(text.to_owned())
    } else {
        if !text.is_empty() {
            node.content
                .insert("#text".to_owned(), Value::String(text.to_owned()));
        }
        Value::Object(node.content)
    };
    if let Some(parent) = stack.last_mut() {
        match parent.content.get_mut(&node.name) {
            Some(Value::Array(values)) => values.push(value),
            Some(existing) => {
                let first = std::mem::replace(existing, Value::Null);
                *existing = Value::Array(vec![first, value]);
            }
            None => {
                parent.content.insert(node.name, value);
            }
        }
        Ok(())
    } else if root.is_none() {
        *root = Some((node.name, value));
        Ok(())
    } else {
        Err(EngineError::InvalidResponse(ErrorDetail::from(
            "XML response contains multiple root elements",
        )))
    }
}

/// The local name of an element or attribute. A name that is not UTF-8 is
/// refused: replacing its bytes would make different names equal.
///
/// The whole name must be a namespace QName: an NCName, or two NCNames
/// joined by one `:`. The reader accepts any bytes as a name, and the JSON
/// shape reserves `@` for attributes and `#text` for text: `<@id>`,
/// `<x:#text>`, `<a:>` or `<1:a>` would read as something they are not.
fn xml_name(name: &str) -> Result<String, EngineError> {
    let (prefix, local) = match name.split_once(':') {
        Some((prefix, local)) => (Some(prefix), local),
        None => (None, name),
    };
    if !is_ncname(local) || prefix.is_some_and(|prefix| !is_ncname(prefix)) {
        return Err(EngineError::InvalidResponse(ErrorDetail::from(
            "XML contains an invalid name",
        )));
    }
    Ok(local.to_owned())
}

/// `NameStartChar` of XML 1.0 (fifth edition) section 2.3, without `:`.
fn is_name_start(character: char) -> bool {
    matches!(character,
        'A'..='Z' | '_' | 'a'..='z'
        | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}'
        | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}'
        | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}'
        | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}' | '\u{10000}'..='\u{EFFFF}')
}

/// `NameChar` of XML 1.0 (fifth edition) section 2.3, without `:`.
fn is_name_char(character: char) -> bool {
    is_name_start(character)
        || matches!(character,
            '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}

/// An XML namespace NCName: a name start character, then name characters,
/// no colon.
fn is_ncname(name: &str) -> bool {
    let mut characters = name.chars();
    characters.next().is_some_and(is_name_start) && characters.all(is_name_char)
}

#[cfg(test)]
#[path = "response_body_tests.rs"]
mod tests;
