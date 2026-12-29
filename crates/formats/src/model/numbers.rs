//! Race numbers: decals that the game puts on a car according to its livery.

use serde::Serialize;

use super::car::{Matrix, compose, transform};
use super::message::Message;
use crate::wire::Malformed;

/// Groups of places for numbers on a car: front, doors, roof and rear.
const GROUPS: usize = 7;
/// Fonts have the digits 0 to 9, and no car has room for more than this many.
const MAX_DIGITS: usize = 4;

/// A number to project onto the car. The box of the decal is the unit cube around the origin of
/// `matrix`; it is seen along -Y, with X to the right and -Z up.
#[derive(Debug, Serialize)]
pub struct Number {
    pub matrix: Matrix,
    pub digits: Vec<u8>,
    /// Texture with the digits, eight in the first row and two in the second.
    pub font: String,
    pub background: Option<String>,
    pub color: [f32; 4],
    /// Width and height of a digit, on a decal of 1024 x 1024.
    pub size: [f32; 2],
    /// Left edge of the first digit and top edge of all.
    pub start: [f32; 2],
    /// From the left edge of a digit to the next.
    pub advance: f32,
}

impl Number {
    /// Bytes of memory.
    pub fn size(&self) -> usize {
        size_of::<Self>() + self.font.len() + self.background.as_ref().map_or(0, String::len)
    }
}

/// The places a car has for numbers.
#[derive(Default)]
pub struct Places {
    styles: Vec<Style>,
    groups: [Vec<Option<Place>>; GROUPS],
}

struct Style {
    font: String,
    background: String,
    color: [f32; 4],
    size: [f32; 2],
    top: f32,
    /// Between two digits, for numbers with two digits and with more.
    spacing: [f32; 2],
}

struct Place {
    /// Counted from one.
    style: usize,
    bone: String,
    transform: Matrix,
}

/// What a livery says about numbers.
#[derive(Default)]
pub struct Entry {
    number: u64,
    /// Fills up with zeros to this many digits.
    padding: usize,
    /// For every group the place to use, counted from one.
    places: [usize; GROUPS],
}

impl Entry {
    pub fn parse(preset: &Message) -> Result<Self, Malformed> {
        let places = preset.message(15)?;
        Ok(Self {
            number: preset.number(13),
            padding: preset.number(14).min(MAX_DIGITS as u64) as usize,
            places: std::array::from_fn(|group| places.number(group as u32 + 1) as usize),
        })
    }
}

impl Places {
    /// Reads them from the car in an `.actor`.
    pub fn parse(car: &Message) -> Result<Self, Malformed> {
        // Spacings may be negative.
        let pixels = |message: &Message, field| message.number(field) as i64 as f32;
        let styles = car.messages(51).map(|style| {
            let style = style?;
            Ok(Style {
                font: style.text(4).to_owned(),
                background: style.text(5).to_owned(),
                color: style.vector(7)?,
                size: [pixels(&style, 8), pixels(&style, 9)],
                top: pixels(&style, 10),
                spacing: [pixels(&style, 11), pixels(&style, 16)],
            })
        });
        let positions = car.message(52)?;
        let mut groups: [Vec<Option<Place>>; GROUPS] = Default::default();
        for (group, field) in groups.iter_mut().zip(1..) {
            for place in positions.messages(field) {
                let place = place?;
                group.push(place.flag(1).then_some(Place {
                    style: place.number(2) as usize,
                    bone: place.text(3).to_owned(),
                    transform: transform(&[place.vector(4)?, place.vector(5)?, place.vector(6)?]),
                }));
            }
        }
        Ok(Self { styles: styles.collect::<Result<_, Malformed>>()?, groups })
    }

    /// The numbers of a livery; `bone` gives the placement of a bone.
    pub fn numbers(&self, entry: &Entry, bone: impl Fn(&str) -> Option<Matrix>) -> Vec<Number> {
        let digits = format!("{:0width$}", entry.number, width = entry.padding.max(1));
        if digits.len() > MAX_DIGITS {
            return Vec::new();
        }
        let digits: Vec<u8> = digits.bytes().map(|digit| digit - b'0').collect();
        let places = self.groups.iter().zip(entry.places);
        let places = places.filter_map(|(group, place)| group.get(place.checked_sub(1)?)?.as_ref());
        let numbers = places.filter_map(|place| {
            let style = self.styles.get(place.style.checked_sub(1)?)?;
            let advance = style.size[0] + style.spacing[usize::from(digits.len() > 2)];
            let width = style.size[0] + advance * (digits.len() - 1) as f32;
            Some(Number {
                matrix: compose(&bone(&place.bone)?, &place.transform),
                digits: digits.clone(),
                font: style.font.clone(),
                background: Some(style.background.clone()).filter(|background| !background.is_empty()),
                color: style.color,
                size: style.size,
                start: [512.0 - width / 2.0, style.top],
                advance,
            })
        });
        numbers.collect()
    }
}
