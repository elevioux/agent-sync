//! Format-neutral handling of the MCP fields this tool does not model.
//!
//! Agents keep adding keys to their MCP config (Cursor `envFile`, Codex `cwd`,
//! `bearer_token_env_var`, timeouts …). Importing an entry must not lose them,
//! so they are stored in [`crate::models::McpManifest::extra`] as plain JSON
//! values and written back only to a target using the same config format.

use serde_json::{Map, Number, Value};
use toml_edit::{Array, InlineTable, Item, Value as TomlValue};

pub const FORMAT_JSON: &str = "json";
pub const FORMAT_TOML: &str = "toml";

/// Convert a parsed TOML item into the JSON value stored in the library.
pub fn toml_item_to_json(item: &Item) -> Option<Value> {
    match item {
        Item::None => None,
        Item::Value(value) => toml_value_to_json(value),
        Item::Table(table) => {
            let mut out = Map::new();
            for (key, item) in table.iter() {
                if let Some(value) = toml_item_to_json(item) {
                    out.insert(key.to_string(), value);
                }
            }
            Some(Value::Object(out))
        }
        Item::ArrayOfTables(items) => {
            let mut out = Vec::new();
            for table in items.iter() {
                let mut entry = Map::new();
                for (key, item) in table.iter() {
                    if let Some(value) = toml_item_to_json(item) {
                        entry.insert(key.to_string(), value);
                    }
                }
                out.push(Value::Object(entry));
            }
            Some(Value::Array(out))
        }
    }
}

fn toml_value_to_json(value: &TomlValue) -> Option<Value> {
    match value {
        TomlValue::String(s) => Some(Value::String(s.value().clone())),
        TomlValue::Integer(i) => Some(Value::Number(Number::from(*i.value()))),
        TomlValue::Float(f) => Number::from_f64(*f.value()).map(Value::Number),
        TomlValue::Boolean(b) => Some(Value::Bool(*b.value())),
        TomlValue::Datetime(d) => Some(Value::String(d.value().to_string())),
        TomlValue::Array(items) => {
            let out: Vec<Value> = items.iter().filter_map(toml_value_to_json).collect();
            Some(Value::Array(out))
        }
        TomlValue::InlineTable(table) => {
            let mut out = Map::new();
            for (key, value) in table.iter() {
                if let Some(value) = toml_value_to_json(value) {
                    out.insert(key.to_string(), value);
                }
            }
            Some(Value::Object(out))
        }
    }
}

/// Convert a stored extra value back into a TOML item for `config.toml`.
pub fn json_to_toml_item(value: &Value) -> Option<Item> {
    json_to_toml_value(value).map(Item::Value)
}

fn json_to_toml_value(value: &Value) -> Option<TomlValue> {
    match value {
        Value::Null => None,
        Value::Bool(b) => Some(TomlValue::from(*b)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(TomlValue::from(i))
            } else {
                n.as_f64().and_then(|f| {
                    if f.is_finite() {
                        Some(TomlValue::from(f))
                    } else {
                        None
                    }
                })
            }
        }
        Value::String(s) => Some(TomlValue::from(s.as_str())),
        Value::Array(items) => {
            let mut array = Array::new();
            for item in items {
                if let Some(value) = json_to_toml_value(item) {
                    array.push(value);
                }
            }
            Some(TomlValue::Array(array))
        }
        Value::Object(map) => {
            let mut table = InlineTable::new();
            for (key, item) in map {
                if let Some(value) = json_to_toml_value(item) {
                    table.insert(key.as_str(), value);
                }
            }
            Some(TomlValue::InlineTable(table))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn roundtrip_toml(raw: &str) -> Value {
        let doc = raw.parse::<toml_edit::DocumentMut>().unwrap();
        let item = doc.get("value").expect("value key");
        toml_item_to_json(item).expect("json value")
    }

    #[test]
    fn toml_scalars_maps_and_arrays_become_json() {
        assert_eq!(roundtrip_toml("value = \"hi\""), json!("hi"));
        assert_eq!(roundtrip_toml("value = 3"), json!(3));
        assert_eq!(roundtrip_toml("value = true"), json!(true));
        assert_eq!(
            roundtrip_toml("value = [\"a\", \"b\"]"),
            json!(["a", "b"])
        );
        assert_eq!(
            roundtrip_toml("value = { X-Auth = \"AUTH_ENV\" }"),
            json!({ "X-Auth": "AUTH_ENV" })
        );
    }

    #[test]
    fn nested_tables_become_json_objects() {
        let doc = "[value]\nkey = \"v\"\n[value.inner]\nflag = false\n"
            .parse::<toml_edit::DocumentMut>()
            .unwrap();
        assert_eq!(
            toml_item_to_json(doc.get("value").unwrap()).unwrap(),
            json!({ "key": "v", "inner": { "flag": false } })
        );
    }

    #[test]
    fn json_extras_write_back_as_toml() {
        let item = json_to_toml_item(&json!({
            "cwd": "/tmp/x",
            "startup_timeout_sec": 20,
            "env_http_headers": { "X-Auth": "AUTH_ENV" },
            "enabled_tools": ["read", "write"],
        }))
        .unwrap();
        let mut table = toml_edit::Table::new();
        table.insert("extra", item);
        let rendered = table.to_string();
        assert!(rendered.contains("cwd = \"/tmp/x\""));
        assert!(rendered.contains("startup_timeout_sec = 20"));
        assert!(rendered.contains("X-Auth = \"AUTH_ENV\""));
        assert!(rendered.contains("enabled_tools = [\"read\", \"write\"]"));
    }

    #[test]
    fn null_and_non_finite_numbers_are_dropped() {
        assert!(json_to_toml_item(&Value::Null).is_none());
        assert!(json_to_toml_item(&json!([Value::Null])).is_some());
    }
}
