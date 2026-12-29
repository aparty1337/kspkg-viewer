//! Protobuf schemas embedded in the game executable.

use std::collections::HashMap;

use memchr::memmem;
use prost::Message as _;
use prost_types::field_descriptor_proto::{Label, Type};
use prost_types::{DescriptorProto, EnumDescriptorProto, FileDescriptorProto};

use crate::wire::{Fields, Raw};

pub type MessageId = u32;
pub type EnumId = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bool,
    Int,
    Uint,
    /// Zigzag-encoded signed integer.
    Sint,
    Fixed32,
    Fixed64,
    Sfixed32,
    Sfixed64,
    Float,
    Double,
    Text,
    Bytes,
    Enum(EnumId),
    Message(MessageId),
}

#[derive(Debug)]
pub struct Field {
    pub number: u32,
    pub name: String,
    pub kind: Kind,
    pub repeated: bool,
}

#[derive(Debug)]
pub struct Message {
    pub name: String,
    /// Sorted by number.
    pub fields: Vec<Field>,
}

impl Message {
    pub fn field(&self, number: u32) -> Option<&Field> {
        self.fields.binary_search_by_key(&number, |field| field.number).ok().map(|at| &self.fields[at])
    }
}

#[derive(Debug)]
pub struct Enum {
    pub name: String,
    values: Vec<(i32, String)>,
}

impl Enum {
    pub fn value(&self, number: i32) -> Option<&str> {
        self.values.iter().find(|(value, _)| *value == number).map(|(_, name)| name.as_str())
    }
}

#[derive(Debug, Default)]
pub struct Schema {
    messages: Vec<Message>,
    enums: Vec<Enum>,
    by_name: HashMap<String, MessageId>,
}

impl Schema {
    /// Collects every schema found in the bytes of the game executable.
    pub fn from_executable(executable: &[u8]) -> Self {
        let mut files: HashMap<String, FileDescriptorProto> = HashMap::new();
        for end in memmem::find_iter(executable, b".proto").map(|at| at + 6) {
            if let Some(file) = descriptor_ending_name_at(executable, end) {
                files.entry(file.name().to_owned()).or_insert(file);
            }
        }
        let mut files: Vec<_> = files.into_values().collect();
        files.sort_unstable_by(|a, b| a.name().cmp(b.name()));
        Self::new(&files)
    }

    fn new(files: &[FileDescriptorProto]) -> Self {
        let mut found = Found::default();
        for file in files {
            let scope = match file.package() {
                "" => String::new(),
                package => format!(".{package}"),
            };
            found.enums(&scope, &file.enum_type);
            found.messages(&scope, &file.message_type);
        }
        let messages = found
            .messages
            .iter()
            .map(|(name, message)| Message { name: name[1..].to_owned(), fields: found.fields(message) });
        let enums = found.enums.iter().map(|(name, item)| Enum {
            name: name[1..].to_owned(),
            values: item.value.iter().map(|value| (value.number(), value.name().to_owned())).collect(),
        });
        Self {
            messages: messages.collect(),
            enums: enums.collect(),
            by_name: found.message_ids.iter().map(|(name, &id)| (name[1..].to_owned(), id)).collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    pub fn message(&self, id: MessageId) -> &Message {
        &self.messages[id as usize]
    }

    pub fn find(&self, name: &str) -> Option<MessageId> {
        self.by_name.get(name).copied()
    }

    pub fn enumeration(&self, id: EnumId) -> &Enum {
        &self.enums[id as usize]
    }
}

/// A descriptor starts with its file name as field 1; its length is not stored, so it runs for as
/// long as the fields look like one.
fn descriptor_ending_name_at(data: &[u8], name_end: usize) -> Option<FileDescriptorProto> {
    const MAX_NAME: usize = 127;
    let name_len = (6..=MAX_NAME.min(name_end.checked_sub(2)?))
        .find(|&len| data[name_end - len - 1] == len as u8 && data[name_end - len - 2] == 0x0A)?;
    let start = name_end - name_len - 2;

    let mut fields = Fields::new(data, start..data.len());
    let mut end = start;
    let mut seen_name = false;
    while let Some(Ok((number, raw))) = fields.next() {
        let expected = match number {
            1 => matches!(raw, Raw::Bytes(_)) && !std::mem::replace(&mut seen_name, true),
            2..=9 | 12 => matches!(raw, Raw::Bytes(_)),
            10 | 11 | 14 => matches!(raw, Raw::Varint(_)),
            _ => false,
        };
        if !expected {
            break;
        }
        end = fields.position();
    }
    FileDescriptorProto::decode(&data[start..end]).ok()
}

/// Declarations by fully qualified name (`.package.Outer.Inner`), as fields refer to them.
#[derive(Default)]
struct Found<'a> {
    messages: Vec<(String, &'a DescriptorProto)>,
    enums: Vec<(String, &'a EnumDescriptorProto)>,
    message_ids: HashMap<String, MessageId>,
    enum_ids: HashMap<String, EnumId>,
}

impl<'a> Found<'a> {
    fn messages(&mut self, scope: &str, messages: &'a [DescriptorProto]) {
        for message in messages {
            let name = format!("{scope}.{}", message.name());
            self.enums(&name, &message.enum_type);
            self.messages(&name, &message.nested_type);
            self.message_ids.insert(name.clone(), self.messages.len() as MessageId);
            self.messages.push((name, message));
        }
    }

    fn enums(&mut self, scope: &str, enums: &'a [EnumDescriptorProto]) {
        for item in enums {
            let name = format!("{scope}.{}", item.name());
            self.enum_ids.insert(name.clone(), self.enums.len() as EnumId);
            self.enums.push((name, item));
        }
    }

    fn fields(&self, message: &DescriptorProto) -> Vec<Field> {
        let mut fields: Vec<Field> = message
            .field
            .iter()
            .filter_map(|field| {
                let kind = match field.r#type() {
                    Type::Bool => Kind::Bool,
                    Type::Int32 | Type::Int64 => Kind::Int,
                    Type::Uint32 | Type::Uint64 => Kind::Uint,
                    Type::Sint32 | Type::Sint64 => Kind::Sint,
                    Type::Fixed32 => Kind::Fixed32,
                    Type::Fixed64 => Kind::Fixed64,
                    Type::Sfixed32 => Kind::Sfixed32,
                    Type::Sfixed64 => Kind::Sfixed64,
                    Type::Float => Kind::Float,
                    Type::Double => Kind::Double,
                    Type::String => Kind::Text,
                    Type::Bytes => Kind::Bytes,
                    Type::Enum => Kind::Enum(*self.enum_ids.get(field.type_name())?),
                    Type::Message => Kind::Message(*self.message_ids.get(field.type_name())?),
                    Type::Group => return None,
                };
                Some(Field {
                    number: field.number() as u32,
                    name: field.name().to_owned(),
                    kind,
                    repeated: field.label() == Label::Repeated,
                })
            })
            .collect();
        fields.sort_unstable_by_key(|field| field.number);
        fields
    }
}
