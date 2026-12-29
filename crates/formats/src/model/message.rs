//! Random access to the fields of small messages.

use std::ops::Range;

use crate::wire::{Fields, Malformed, Raw};

/// A message with its fields located. Absent fields read as their protobuf defaults.
#[derive(Debug)]
pub struct Message<'a> {
    data: &'a [u8],
    fields: Vec<(u32, Raw)>,
}

impl<'a> Message<'a> {
    pub fn new(data: &'a [u8]) -> Result<Self, Malformed> {
        Self::within(data, 0..data.len())
    }

    fn within(data: &'a [u8], range: Range<usize>) -> Result<Self, Malformed> {
        Ok(Self { data, fields: Fields::new(data, range).collect::<Result<_, _>>()? })
    }

    fn all(&self, number: u32) -> impl Iterator<Item = &Raw> {
        self.fields.iter().filter(move |field| field.0 == number).map(|field| &field.1)
    }

    /// The last value counts, as in protobuf.
    fn last(&self, number: u32) -> Option<&Raw> {
        self.fields.iter().rev().find(|field| field.0 == number).map(|field| &field.1)
    }

    pub fn has(&self, number: u32) -> bool {
        self.last(number).is_some()
    }

    pub fn bytes(&self, number: u32) -> Option<Range<usize>> {
        self.ranges(number).last()
    }

    pub fn ranges(&self, number: u32) -> impl Iterator<Item = Range<usize>> {
        self.all(number).filter_map(|raw| match raw {
            Raw::Bytes(range) => Some(range.clone()),
            _ => None,
        })
    }

    /// Empty when the field is absent or not text.
    pub fn text(&self, number: u32) -> &'a str {
        self.texts(number).last().unwrap_or("")
    }

    pub fn texts(&self, number: u32) -> impl Iterator<Item = &'a str> {
        let data = self.data;
        self.ranges(number).filter_map(move |range| std::str::from_utf8(&data[range]).ok())
    }

    pub fn message(&self, number: u32) -> Result<Self, Malformed> {
        Self::within(self.data, self.bytes(number).unwrap_or(0..0))
    }

    pub fn messages(&self, number: u32) -> impl Iterator<Item = Result<Self, Malformed>> {
        self.ranges(number).map(|range| Self::within(self.data, range))
    }

    pub fn number(&self, number: u32) -> u64 {
        match self.last(number) {
            Some(Raw::Varint(value)) => *value,
            _ => 0,
        }
    }

    pub fn flag(&self, number: u32) -> bool {
        self.number(number) != 0
    }

    pub fn float(&self, number: u32) -> f32 {
        match self.last(number) {
            Some(Raw::Fixed32(bits)) => f32::from_bits(*bits),
            _ => 0.0,
        }
    }

    /// Fields 1 to `N` of the message in field `number`.
    pub fn vector<const N: usize>(&self, number: u32) -> Result<[f32; N], Malformed> {
        let vector = self.message(number)?;
        Ok(std::array::from_fn(|at| vector.float(at as u32 + 1)))
    }
}
