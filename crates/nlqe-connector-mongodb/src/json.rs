//! A tiny JSON value with `mongosh` shell helpers.

/// A JSON value; `Shell` is printed verbatim (`NumberDecimal("1")`, `ISODate(...)`).
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
    Shell(String),
}

/// A JSON string literal, escaped.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Json {
    pub fn obj(pairs: Vec<(&str, Json)>) -> Json {
        Json::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    pub fn str(s: impl Into<String>) -> Json {
        Json::Str(s.into())
    }

    /// Single-line form: `{ "k": v }`, `[a, b]`.
    pub fn to_inline(&self) -> String {
        match self {
            Json::Null => "null".into(),
            Json::Bool(b) => b.to_string(),
            Json::Int(i) => i.to_string(),
            Json::Float(f) => f.to_string(),
            Json::Str(s) => quote(s),
            Json::Shell(s) => s.clone(),
            Json::Array(items) => format!("[{}]", items.iter().map(Json::to_inline).collect::<Vec<_>>().join(", ")),
            Json::Object(pairs) if pairs.is_empty() => "{}".into(),
            Json::Object(pairs) => {
                let inner: Vec<String> = pairs.iter().map(|(k, v)| format!("{}: {}", quote(k), v.to_inline())).collect();
                format!("{{ {} }}", inner.join(", "))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_format() {
        let j = Json::Object(vec![
            ("a".into(), Json::Array(vec![Json::Int(1), Json::Float(2.5), Json::Null])),
            ("b".into(), Json::Object(vec![])),
            ("c".into(), Json::Str("say \"hi\"\\\n".into())),
            ("d".into(), Json::Shell("NumberDecimal(\"1\")".into())),
            ("e".into(), Json::Bool(true)),
        ]);
        assert_eq!(j.to_inline(), r#"{ "a": [1, 2.5, null], "b": {}, "c": "say \"hi\"\\\n", "d": NumberDecimal("1"), "e": true }"#);
    }
}
