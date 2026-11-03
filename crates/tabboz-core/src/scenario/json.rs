//! Strict JSON reader for scenario files.
//!
//! `serde_json::Value` silently keeps the last of two duplicate keys and
//! cannot tell `2` from `2.0`, and both matter to the format (spec rules 1
//! and 5). This reader is a serde `Visitor` that builds its own tree,
//! rejecting duplicate keys and out-of-range integers as it goes and keeping
//! integers apart from floats. It tracks the path of the value being read, so
//! every error, syntax errors included, is reported where it happened.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt;

use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};

use crate::error::{JsonPath, PathSegment, ScenarioError, ScenarioErrorKind};

/// Largest magnitude of a format *int*: `2^53 - 1`.
pub(crate) const MAX_INT: i64 = 9_007_199_254_740_991;

/// A parsed JSON value. Objects keep their members in document order; their
/// keys are unique.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    /// A number written without a fraction or exponent, within `±MAX_INT`.
    Int(i64),
    /// A number written with a fraction or exponent (always finite).
    Float(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Name of the JSON type, as used in error messages.
    pub(crate) fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "boolean",
            Self::Int(_) => "integer",
            Self::Float(_) => "number",
            Self::String(_) => "string",
            Self::Array(_) => "array",
            Self::Object(_) => "object",
        }
    }
}

/// Parses `text` into a [`Json`] tree.
///
/// # Errors
///
/// Returns a [`ScenarioError`] for invalid JSON (at the path where parsing
/// failed, or `$`), a duplicate key, or an integer outside `±(2^53-1)`.
pub(crate) fn parse(text: &str) -> Result<Json, ScenarioError> {
    let ctx = Context::default();
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let result = Node(&ctx)
        .deserialize(&mut deserializer)
        .and_then(|value| deserializer.end().map(|()| value));
    result.map_err(|error| {
        // On error the path stack is left as it was where reading stopped.
        let path = JsonPath::from(ctx.path.take());
        let kind = ctx
            .error
            .take()
            .unwrap_or_else(|| ScenarioErrorKind::Syntax {
                message: error.to_string(),
            });
        ScenarioError::new(path, kind)
    })
}

/// State shared by every level of the reader.
#[derive(Default)]
struct Context {
    /// Path of the value being read. Segments are pushed before a child is
    /// read and popped after it succeeds, so after a failure the stack holds
    /// the path where reading stopped.
    path: RefCell<Vec<PathSegment>>,
    /// Error raised by the reader itself (serde only carries a message).
    error: RefCell<Option<ScenarioErrorKind>>,
}

impl Context {
    fn push(&self, segment: PathSegment) {
        self.path.borrow_mut().push(segment);
    }

    fn pop(&self) {
        self.path.borrow_mut().pop();
    }

    fn fail<E: de::Error>(&self, kind: ScenarioErrorKind) -> E {
        *self.error.borrow_mut() = Some(kind);
        E::custom("invalid scenario")
    }
}

/// Seed and visitor for one JSON value.
#[derive(Clone, Copy)]
struct Node<'c>(&'c Context);

impl<'de> DeserializeSeed<'de> for Node<'_> {
    type Value = Json;

    fn deserialize<D: de::Deserializer<'de>>(self, deserializer: D) -> Result<Json, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Node<'_> {
    type Value = Json;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E: de::Error>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Json, E> {
        Ok(Json::Bool(v))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Json, E> {
        if (-MAX_INT..=MAX_INT).contains(&v) {
            Ok(Json::Int(v))
        } else {
            Err(self.0.fail(int_out_of_range(v)))
        }
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Json, E> {
        match i64::try_from(v) {
            Ok(v) => self.visit_i64(v),
            Err(_) => Err(self.0.fail(int_out_of_range(v))),
        }
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Json, E> {
        // serde_json already rejects overflowing literals such as `1e999`;
        // this keeps the guarantee if a future version does not.
        if v.is_finite() {
            Ok(Json::Float(v))
        } else {
            Err(self.0.fail(ScenarioErrorKind::OutOfRange {
                value: format!("{v:?}"),
                min: (-MAX_INT).to_string(),
                max: MAX_INT.to_string(),
            }))
        }
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Json, E> {
        Ok(Json::String(v.to_owned()))
    }

    fn visit_string<E: de::Error>(self, v: String) -> Result<Json, E> {
        Ok(Json::String(v))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Json, A::Error> {
        let mut elements = Vec::new();
        loop {
            self.0.push(PathSegment::Index(elements.len()));
            let Some(element) = seq.next_element_seed(self)? else {
                self.0.pop();
                return Ok(Json::Array(elements));
            };
            self.0.pop();
            elements.push(element);
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
        let mut members = Vec::new();
        let mut seen = BTreeSet::new();
        while let Some(key) = map.next_key::<String>()? {
            self.0.push(PathSegment::Key(key.clone()));
            if !seen.insert(key.clone()) {
                return Err(self.0.fail(ScenarioErrorKind::DuplicateKey { key }));
            }
            let value = map.next_value_seed(self)?;
            self.0.pop();
            members.push((key, value));
        }
        Ok(Json::Object(members))
    }
}

fn int_out_of_range(value: impl fmt::Display) -> ScenarioErrorKind {
    ScenarioErrorKind::OutOfRange {
        value: value.to_string(),
        min: (-MAX_INT).to_string(),
        max: MAX_INT.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Json, parse};

    fn error(text: &str) -> String {
        match parse(text) {
            Ok(value) => panic!("expected an error, parsed {value:?}"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn integers_and_floats_stay_apart() {
        let value = parse(r#"{"a": 2, "b": 2.0, "c": 2e0, "d": -9007199254740991}"#);
        assert_eq!(
            value,
            Ok(Json::Object(vec![
                ("a".into(), Json::Int(2)),
                ("b".into(), Json::Float(2.0)),
                ("c".into(), Json::Float(2.0)),
                ("d".into(), Json::Int(-9_007_199_254_740_991)),
            ]))
        );
    }

    #[test]
    fn members_keep_document_order() {
        let value = parse(r#"{"z": null, "a": [true, "s"]}"#);
        assert_eq!(
            value,
            Ok(Json::Object(vec![
                ("z".into(), Json::Null),
                (
                    "a".into(),
                    Json::Array(vec![Json::Bool(true), Json::String("s".into())])
                ),
            ]))
        );
    }

    #[test]
    fn duplicate_keys_are_rejected_at_their_path() {
        assert_eq!(
            error(r#"{"a": [{"k": 1, "k": 2}]}"#),
            r#"a[0].k: duplicate key "k""#
        );
        assert_eq!(error(r#"{"k": 1, "k": 1}"#), r#"k: duplicate key "k""#);
    }

    #[test]
    fn integers_outside_53_bits_are_rejected() {
        assert_eq!(
            error(r#"{"a": 9007199254740992}"#),
            "a: 9007199254740992 is outside [-9007199254740991, 9007199254740991]"
        );
        assert_eq!(
            error(r#"{"a": -9007199254740992}"#),
            "a: -9007199254740992 is outside [-9007199254740991, 9007199254740991]"
        );
        assert_eq!(
            error("[18446744073709551615]"),
            "[0]: 18446744073709551615 is outside [-9007199254740991, 9007199254740991]"
        );
    }

    #[test]
    fn overflowing_float_is_a_syntax_error() {
        assert_eq!(
            error(r#"{"p": [1e999]}"#),
            "p[0]: invalid JSON: number out of range at line 1 column 12"
        );
    }

    #[test]
    fn syntax_errors_report_the_path_and_position() {
        assert_eq!(
            error("{\"a\": {\"b\": tru}}"),
            "a.b: invalid JSON: expected ident at line 1 column 16"
        );
        assert_eq!(
            error("{\"a\": 1,}"),
            "$: invalid JSON: trailing comma at line 1 column 9"
        );
        assert_eq!(
            error("{} x"),
            "$: invalid JSON: trailing characters at line 1 column 4"
        );
        assert_eq!(
            error(""),
            "$: invalid JSON: EOF while parsing a value at line 1 column 0"
        );
    }
}
