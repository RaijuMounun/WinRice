//! JSON reading that refuses duplicate keys (MF-002). `serde_json` keeps the
//! last value of a repeated key without saying so, which would let a manifest
//! show one value in an editor and mean another.

use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};
use std::fmt;

/// Parses JSON into a [`Value`], failing on a duplicate key with the
/// position `serde_json` reports. A leading UTF-8 BOM is skipped (RFC 8259
/// §8.1 allows it; Windows PowerShell 5.1 writes one).
pub fn parse_strict(bytes: &[u8]) -> Result<Value, serde_json::Error> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    serde_json::from_slice::<Strict>(bytes).map(|s| s.0)
}

struct Strict(Value);

impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(StrictVisitor).map(Strict)
    }
}

struct StrictVisitor;

impl<'de> Visitor<'de> for StrictVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }
    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(Value::Number(v.into()))
    }
    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(Value::Number(v.into()))
    }
    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Value, E> {
        Number::from_f64(v)
            .map(Value::Number)
            .ok_or_else(|| E::custom("number out of range"))
    }
    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(Value::String(v.to_owned()))
    }
    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut out = Vec::new();
        while let Some(Strict(v)) = seq.next_element()? {
            out.push(v);
        }
        Ok(Value::Array(out))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut out = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if out.contains_key(&key) {
                return Err(de::Error::custom(format!("duplicate key `{key}`")));
            }
            let Strict(v) = map.next_value()?;
            out.insert(key, v);
        }
        Ok(Value::Object(out))
    }
}

#[cfg(test)]
mod tests {
    use super::parse_strict;

    #[test]
    fn duplicate_keys_fail_with_a_position() {
        let e = parse_strict(b"{\n \"a\": 1,\n \"a\": 2\n}").expect_err("duplicate");
        assert!(e.to_string().contains("duplicate key `a`"), "{e}");
        assert_eq!(e.line(), 3);
    }

    #[test]
    fn nested_duplicates_fail_too() {
        assert!(parse_strict(br#"{"x": [{"b": 1, "b": 1}]}"#).is_err());
    }

    #[test]
    fn a_bom_is_skipped() {
        let v = parse_strict(b"\xEF\xBB\xBF{\"a\": 1}").expect("bom");
        assert_eq!(v["a"], 1);
    }

    #[test]
    fn every_kind_of_value_keeps_its_value() {
        let v =
            parse_strict(br#"{"i": -7, "u": 7, "f": 1.5, "b": true, "n": null, "s": "a\u0042"}"#)
                .expect("valid");
        assert_eq!(
            v,
            serde_json::json!({ "i": -7, "u": 7, "f": 1.5, "b": true, "n": null, "s": "aB" })
        );
    }

    #[test]
    fn plain_json_reads() {
        let v = parse_strict(br#"{"a": [1, 2.5, "s", null, true]}"#).expect("valid");
        assert_eq!(v["a"][2], "s");
    }
}
