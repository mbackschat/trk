//! Reads the files of a project under `.trk`.

use serde_json::{Map, Value};
use toml_edit::{DocumentMut, Item};

pub fn parse(content: &[u8]) -> Result<Map<String, Value>, String> {
    let text = std::str::from_utf8(content).map_err(|_| "it is no UTF-8 text")?;
    let document: DocumentMut = text.parse().map_err(|error: toml_edit::TomlError| error.to_string().trim_end().to_owned())?;
    Ok(document.as_table().iter().map(|(key, item)| (key.to_owned(), plain(item))).collect())
}

/// What TOML says, without how it is written. Floats and dates become null, which no setting accepts.
fn plain(item: &Item) -> Value {
    if let Some(table) = item.as_table_like() {
        return Value::Object(table.iter().map(|(key, item)| (key.to_owned(), plain(item))).collect());
    }
    if let Some(tables) = item.as_array_of_tables() {
        return tables.iter().map(|table| plain(&Item::Table(table.clone()))).collect();
    }
    if let Some(list) = item.as_array() {
        return list.iter().map(|value| plain(&Item::Value(value.clone()))).collect();
    }
    item.as_str().map(Value::from).or_else(|| item.as_integer().map(Value::from)).or_else(|| item.as_bool().map(Value::from)).unwrap_or_default()
}
