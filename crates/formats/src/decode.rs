//! Turns a protobuf message into something to look at, one level at a time.
//!
//! Scenes and meshes run to hundreds of megabytes, so nested messages are only described here and
//! decoded when asked for by their byte range.

use std::ops::Range;

use serde::Serialize;

use crate::schema::{Kind, MessageId, Schema};
use crate::wire::{Fields, Malformed, Raw, varint};

/// Longest text shown in a node; the rest can be read from the file.
const MAX_TEXT: usize = 4096;
const PREVIEW_ITEMS: usize = 8;
/// Messages up to this size get a one-line summary.
const SUMMARY_BYTES: usize = 400;
/// Deeper nesting than any game file has.
const MAX_DEPTH: usize = 32;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Node {
    pub number: u32,
    /// `None` when the schema does not know the field.
    pub name: Option<String>,
    #[serde(flatten)]
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Value {
    Message {
        range: Range<usize>,
        r#type: Option<MessageId>,
        type_name: Option<String>,
        summary: String,
    },
    /// `cut` when `text` is only the start of what is at `range`.
    Text {
        text: String,
        range: Range<usize>,
        cut: bool,
    },
    Number {
        text: String,
    },
    Bool {
        value: bool,
    },
    Enum {
        name: Option<String>,
        number: i32,
    },
    List {
        range: Range<usize>,
        count: usize,
        item: &'static str,
        preview: Vec<String>,
    },
    Bytes {
        range: Range<usize>,
    },
}

impl Schema {
    /// Decodes the fields of the message at `range`. Without a type, or for fields the schema does
    /// not know, values are shown the way they look most plausible.
    pub fn decode<'a>(
        &'a self,
        data: &'a [u8],
        range: Range<usize>,
        message: Option<MessageId>,
    ) -> impl Iterator<Item = Result<Node, Malformed>> + 'a {
        let message = message.map(|id| self.message(id));
        Fields::new(data, range).map(move |field| {
            let (number, raw) = field?;
            let field = message.and_then(|message| message.field(number));
            let known = field.and_then(|field| self.known(data, &raw, field.kind));
            Ok(Node {
                number,
                name: field.map(|field| field.name.clone()),
                value: known.unwrap_or_else(|| self.unknown(data, raw)),
            })
        })
    }

    /// The whole message as indented text, for comparing two versions of a file. Long lists are cut
    /// short but carry a checksum. Stops at `limit` bytes.
    pub fn print(&self, data: &[u8], message: Option<MessageId>, limit: usize) -> Result<String, Malformed> {
        let mut out = String::new();
        self.print_fields(data, 0..data.len(), message, 0, limit, &mut out)?;
        Ok(out)
    }

    fn print_fields(
        &self,
        data: &[u8],
        range: Range<usize>,
        message: Option<MessageId>,
        depth: usize,
        limit: usize,
        out: &mut String,
    ) -> Result<(), Malformed> {
        for node in self.decode(data, range, message) {
            if out.len() >= limit {
                break;
            }
            let node = node?;
            out.extend(std::iter::repeat_n("  ", depth));
            out.push_str(&node.name.unwrap_or_else(|| format!("#{}", node.number)));
            let value = match node.value {
                Value::Message { range, r#type, .. } if depth < MAX_DEPTH => {
                    out.push('\n');
                    self.print_fields(data, range, r#type, depth + 1, limit, out)?;
                    continue;
                }
                Value::Message { range, .. } | Value::Bytes { range } => {
                    format!("{} bytes, {:08x}", range.len(), checksum(&data[range]))
                }
                Value::Text { text, range, cut: true } => {
                    format!("{text:?}... {} bytes, {:08x}", range.len(), checksum(&data[range]))
                }
                Value::Text { text, .. } => format!("{text:?}"),
                Value::Number { text } => text,
                Value::Bool { value } => value.to_string(),
                Value::Enum { name, number } => name.unwrap_or_else(|| number.to_string()),
                Value::List { range, count, preview, .. } if count > preview.len() => {
                    let checksum = checksum(&data[range]);
                    format!("[{}, ... {count} items, {checksum:08x}]", preview.join(", "))
                }
                Value::List { preview, .. } => format!("[{}]", preview.join(", ")),
            };
            out.push_str(": ");
            out.push_str(&value);
            out.push('\n');
        }
        Ok(())
    }

    /// `None` when the bytes do not fit the declared type.
    fn known(&self, data: &[u8], raw: &Raw, kind: Kind) -> Option<Value> {
        if let Raw::Bytes(range) = raw {
            return match kind {
                Kind::Message(id) => Some(Value::Message {
                    range: range.clone(),
                    r#type: Some(id),
                    type_name: Some(self.message(id).name.clone()),
                    summary: self.summary(data, range.clone(), Some(id)),
                }),
                Kind::Text => {
                    std::str::from_utf8(&data[range.clone()]).ok().map(|full| text(full, range.clone()))
                }
                Kind::Bytes => Some(Value::Bytes { range: range.clone() }),
                _ => self.list(data, range.clone(), kind),
            };
        }
        self.scalar(raw, kind)
    }

    fn scalar(&self, raw: &Raw, kind: Kind) -> Option<Value> {
        let text = match (raw, kind) {
            (&Raw::Varint(value), Kind::Bool) => return Some(Value::Bool { value: value != 0 }),
            (&Raw::Varint(value), Kind::Enum(id)) => {
                let number = value as i32;
                let name = self.enumeration(id).value(number).map(str::to_owned);
                return Some(Value::Enum { name, number });
            }
            (&Raw::Varint(value), Kind::Int) => (value as i64).to_string(),
            (&Raw::Varint(value), Kind::Uint) => value.to_string(),
            (&Raw::Varint(value), Kind::Sint) => ((value >> 1) as i64 ^ -((value & 1) as i64)).to_string(),
            (&Raw::Fixed32(value), Kind::Fixed32) => value.to_string(),
            (&Raw::Fixed32(value), Kind::Sfixed32) => (value as i32).to_string(),
            (&Raw::Fixed32(value), Kind::Float) => f32::from_bits(value).to_string(),
            (&Raw::Fixed64(value), Kind::Fixed64) => value.to_string(),
            (&Raw::Fixed64(value), Kind::Sfixed64) => (value as i64).to_string(),
            (&Raw::Fixed64(value), Kind::Double) => f64::from_bits(value).to_string(),
            _ => return None,
        };
        Some(Value::Number { text })
    }

    /// A packed list of scalars.
    fn list(&self, data: &[u8], range: Range<usize>, kind: Kind) -> Option<Value> {
        let bytes = &data[range.clone()];
        let width = match kind {
            Kind::Float | Kind::Fixed32 | Kind::Sfixed32 => 4,
            Kind::Double | Kind::Fixed64 | Kind::Sfixed64 => 8,
            _ => 0,
        };
        let mut preview = Vec::new();
        let count = if width > 0 {
            if !bytes.len().is_multiple_of(width) {
                return None;
            }
            for item in bytes.chunks_exact(width).take(PREVIEW_ITEMS) {
                preview.push(match width {
                    4 => Raw::Fixed32(u32::from_le_bytes(item.try_into().unwrap())),
                    _ => Raw::Fixed64(u64::from_le_bytes(item.try_into().unwrap())),
                });
            }
            bytes.len() / width
        } else {
            let mut at = 0;
            while at < bytes.len() && preview.len() < PREVIEW_ITEMS {
                preview.push(Raw::Varint(varint(bytes, &mut at).ok()?));
            }
            bytes.iter().filter(|&&byte| byte < 0x80).count()
        };
        let preview = preview.iter().filter_map(|raw| self.scalar(raw, kind)).map(|value| match value {
            Value::Number { text } => text,
            Value::Bool { value } => value.to_string(),
            Value::Enum { name, number } => name.unwrap_or_else(|| number.to_string()),
            _ => unreachable!("scalars are never nested"),
        });
        let item = match kind {
            Kind::Bool => "bool",
            Kind::Float => "float",
            Kind::Double => "double",
            Kind::Enum(_) => "enum",
            _ => "int",
        };
        Some(Value::List { count, item, preview: preview.collect(), range })
    }

    fn unknown(&self, data: &[u8], raw: Raw) -> Value {
        match raw {
            Raw::Varint(value) => Value::Number { text: value.to_string() },
            Raw::Fixed32(value) => Value::Number { text: f32::from_bits(value).to_string() },
            Raw::Fixed64(value) => Value::Number { text: f64::from_bits(value).to_string() },
            Raw::Bytes(range) => {
                let bytes = &data[range.clone()];
                let printable = |text: &&str| !text.chars().any(|c| c.is_control() && !c.is_whitespace());
                if let Some(plain) = std::str::from_utf8(bytes).ok().filter(printable) {
                    text(plain, range)
                } else if Fields::new(data, range.clone()).all(|field| field.is_ok()) {
                    let summary = self.summary(data, range.clone(), None);
                    Value::Message { range, r#type: None, type_name: None, summary }
                } else {
                    Value::Bytes { range }
                }
            }
        }
    }

    /// One line that tells messages of the same type apart.
    fn summary(&self, data: &[u8], range: Range<usize>, message: Option<MessageId>) -> String {
        let Some(message) = message.map(|id| self.message(id)) else { return String::new() };
        let small = range.len() <= SUMMARY_BYTES;
        let mut parts = Vec::new();
        for (number, raw) in Fields::new(data, range).map_while(Result::ok).take(64) {
            let Some(field) = message.field(number) else { continue };
            let value = match (&raw, field.kind) {
                (Raw::Bytes(range), Kind::Text) => match std::str::from_utf8(&data[range.clone()]) {
                    // A name or a path says more than everything else together.
                    Ok(text) if !text.is_empty() => return text.chars().take(200).collect(),
                    _ => continue,
                },
                (Raw::Bytes(_), _) => continue,
                _ if !small || parts.len() == 6 => continue,
                _ => match self.scalar(&raw, field.kind) {
                    Some(Value::Number { text }) => text,
                    Some(Value::Bool { value }) => value.to_string(),
                    Some(Value::Enum { name, number }) => name.unwrap_or_else(|| number.to_string()),
                    _ => continue,
                },
            };
            parts.push(format!("{} {value}", field.name));
        }
        parts.join(", ")
    }

    /// Bytes of a message that the type accounts for; `None` when they contradict it.
    pub fn coverage(
        &self,
        data: &[u8],
        range: Range<usize>,
        message: MessageId,
        depth: usize,
    ) -> Option<usize> {
        if depth > MAX_DEPTH {
            return None;
        }
        let message = self.message(message);
        let mut known = 0;
        let mut fields = Fields::new(data, range.clone());
        let mut start = range.start;
        while let Some(field) = fields.next() {
            let (number, raw) = field.ok()?;
            let size = fields.position() - start;
            start = fields.position();
            let Some(field) = message.field(number) else { continue };
            known += match (&raw, field.kind) {
                (Raw::Bytes(range), Kind::Message(id)) => {
                    size - range.len() + self.coverage(data, range.clone(), id, depth + 1).unwrap_or(0)
                }
                (Raw::Bytes(range), Kind::Text) if std::str::from_utf8(&data[range.clone()]).is_err() => 0,
                (Raw::Bytes(_), Kind::Text | Kind::Bytes) => size,
                (Raw::Bytes(range), kind) if field.repeated => {
                    self.list(data, range.clone(), kind).map_or(0, |_| size)
                }
                (Raw::Bytes(_), _) => 0,
                (raw, kind) => self.scalar(raw, kind).map_or(0, |_| size),
            };
        }
        Some(known)
    }
}

fn text(text: &str, range: Range<usize>) -> Value {
    let end = text.char_indices().nth(MAX_TEXT).map_or(text.len(), |(at, _)| at);
    Value::Text { text: text[..end].to_owned(), range, cut: end < text.len() }
}

/// FNV-1a, to tell long values apart.
fn checksum(data: &[u8]) -> u32 {
    data.iter().fold(0x811c_9dc5, |hash, &byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guesses_values_without_a_schema() {
        // 1: 5, 2: "hi", 3: { 1: 1.0 }, 4: bytes that are neither text nor a message.
        let data = [0x08, 5, 0x12, 2, b'h', b'i', 0x1A, 5, 0x0D, 0, 0, 0x80, 0x3F, 0x22, 2, 0xFF, 0x01];
        let schema = Schema::default();
        let nodes: Vec<Node> = schema.decode(&data, 0..data.len(), None).map(Result::unwrap).collect();
        assert_eq!(nodes[0].value, Value::Number { text: "5".into() });
        assert_eq!(nodes[1].value, Value::Text { text: "hi".into(), range: 4..6, cut: false });
        assert!(matches!(&nodes[2].value, Value::Message { range, r#type: None, .. } if *range == (8..13)));
        assert_eq!(nodes[3].value, Value::Bytes { range: 15..17 });
        assert!(schema.decode(&data[..12], 0..12, None).last().unwrap().is_err());

        let text = Schema::default().print(&data, None, usize::MAX).unwrap();
        assert_eq!(
            text,
            format!("#1: 5\n#2: \"hi\"\n#3\n  #1: 1\n#4: 2 bytes, {:08x}\n", checksum(&[0xFF, 1]))
        );
    }

    #[test]
    fn long_texts_that_end_differently_print_differently() {
        let print = |last: u8| {
            let mut data = vec![0x0A, 0x89, 0x27];
            data.extend([b'a'; 5000]);
            data.push(last);
            Schema::default().print(&data, None, usize::MAX).unwrap()
        };
        assert_ne!(print(b'b'), print(b'c'));
    }

    #[test]
    fn deep_nesting_does_not_overflow_the_stack() {
        let mut data = vec![0x08, 0];
        for _ in 0..5000 {
            let mut outer = vec![0x0A];
            let mut len = data.len();
            while len >= 0x80 {
                outer.push(len as u8 | 0x80);
                len >>= 7;
            }
            outer.push(len as u8);
            outer.extend(&data);
            data = outer;
        }
        let text = Schema::default().print(&data, None, usize::MAX).unwrap();
        assert_eq!(text.lines().count(), MAX_DEPTH + 1);
    }
}
