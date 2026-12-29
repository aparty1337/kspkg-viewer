//! Liveries: which materials a preset puts on the sections of a car, and in which colours.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::car::{Actor, Garage};
use super::library::{self, Library};
use super::material::Changes;
use super::message::Message;
use super::numbers::Entry;
use super::{ModelError, key, stem, unique};
use crate::wire::Malformed;

/// Prefixes of the material variables that the three channels of a livery colour.
const CHANNELS: [&str; 3] = ["Red_", "Green_", "Blue_"];

/// Longest chain of slots that take their colour from another one.
const MAX_INHERITED: usize = 4;

/// Combinations of versions and liveries; stock cars have 21 at most.
const MAX_LIVERIES: usize = 500;

/// A `.design`: materials for the sections named by its slots.
#[derive(Default)]
pub struct Design {
    slots: Vec<Slot>,
    /// Bytes in the file.
    size: usize,
}

struct Slot {
    section: String,
    name: String,
    material: String,
    optional: bool,
    /// Glass has one channel, everything else three.
    channels: Vec<Channel>,
    glass: bool,
    /// Colours the factory offers.
    colors: Vec<String>,
}

#[derive(Default)]
struct Channel {
    mode: u64,
    /// Material and channel it takes the properties in `inherited` from.
    from: (String, usize),
    inherited: Paint<bool>,
}

const FACTORY: u64 = 1;
const FACTORY_OR_FREE: u64 = 2;
const INHERIT: u64 = 3;

impl Design {
    fn parse(data: &[u8], library: &Library) -> Result<Self, ModelError> {
        let file = Message::new(data)?;
        library.spend(file.ranges(3).count() * library::ENTRY)?;
        let slots = file.messages(3).map(|slot| {
            let slot = slot?;
            let glass = slot.has(7);
            let channels = slot.message(if glass { 7 } else { 6 })?;
            let (count, colors) = if glass { (1, 2) } else { (3, 4) };
            let channel = |field| {
                let channel = channels.message(field)?;
                let flag = |multi, single| {
                    let field = if glass { single } else { multi };
                    field != 0 && channel.flag(field)
                };
                Ok(Channel {
                    mode: channel.number(1),
                    from: (channel.text(20).to_owned(), channel.number(21).min(2) as usize),
                    inherited: Paint {
                        color: flag(33, 32),
                        metalness: flag(34, 0),
                        roughness: flag(35, 0),
                        clearcoat: flag(36, 0),
                        clearcoat_roughness: flag(37, 0),
                        normal: flag(38, 0),
                        emissive: flag(39, 34),
                        opacity: flag(0, 33),
                    },
                })
            };
            Ok(Slot {
                section: slot.text(1).to_ascii_uppercase(),
                name: slot.text(2).to_owned(),
                material: slot.text(3).to_owned(),
                optional: slot.flag(9),
                channels: (1..=count).map(channel).collect::<Result<_, Malformed>>()?,
                glass,
                colors: channels.texts(colors).map(str::to_owned).collect(),
            })
        });
        Ok(Self { slots: slots.collect::<Result<_, Malformed>>()?, size: data.len() })
    }
}

/// Properties of one colour channel.
#[derive(Debug, Clone, Default)]
pub struct Paint<T = Option<f32>, C = T> {
    color: C,
    metalness: T,
    roughness: T,
    clearcoat: T,
    clearcoat_roughness: T,
    normal: T,
    emissive: C,
    opacity: T,
}

pub type Values = Paint<Option<f32>, Option<[f32; 3]>>;

impl Values {
    /// An `.oemmultilayercolor` or `.oemsinglelayercolor`.
    fn factory(data: &[u8], glass: bool) -> Result<Self, Malformed> {
        let file = Message::new(data)?;
        let color = Some(file.vector(3)?);
        // Such a colour leaves the surface as the material has it.
        if file.flag(9) {
            return Ok(Self { color, ..Self::default() });
        }
        if glass {
            return Ok(Self {
                color,
                opacity: Some(file.float(4)),
                emissive: Some(file.vector(5)?),
                ..Self::default()
            });
        }
        Ok(Self {
            color,
            metalness: Some(file.float(4)),
            roughness: Some(file.float(5)),
            clearcoat: Some(file.float(6)),
            clearcoat_roughness: Some(file.float(7)),
            normal: Some(file.float(8)),
            emissive: Some(file.vector(10)?),
            opacity: None,
        })
    }

    /// Keeps what `wanted` names, taking what is missing from `rest`.
    fn only(self, wanted: &Paint<bool>, rest: &Self) -> Self {
        fn pick<T: Copy>(wanted: bool, value: Option<T>, rest: Option<T>) -> Option<T> {
            if wanted { value.or(rest) } else { None }
        }
        Self {
            color: pick(wanted.color, self.color, rest.color),
            metalness: pick(wanted.metalness, self.metalness, rest.metalness),
            roughness: pick(wanted.roughness, self.roughness, rest.roughness),
            clearcoat: pick(wanted.clearcoat, self.clearcoat, rest.clearcoat),
            clearcoat_roughness: pick(
                wanted.clearcoat_roughness,
                self.clearcoat_roughness,
                rest.clearcoat_roughness,
            ),
            normal: pick(wanted.normal, self.normal, rest.normal),
            emissive: pick(wanted.emissive, self.emissive, rest.emissive),
            opacity: pick(wanted.opacity, self.opacity, rest.opacity),
        }
    }
}

/// What a livery chose for the channels of one material.
#[derive(Default)]
struct State {
    enabled: bool,
    channels: Vec<Choice>,
}

#[derive(Default)]
struct Choice {
    /// A colour file, which counts before `values`.
    factory: String,
    values: Option<Values>,
}

impl State {
    /// Reads a state and the material it is for.
    fn parse(state: &Message, glass: bool) -> Result<(String, Self), Malformed> {
        let choice = |field| {
            let choice = state.message(field)?;
            let color: [f32; 3] = choice.vector(1)?;
            let emissive: [f32; 3] = choice.vector(20)?;
            let values = if glass {
                Values {
                    color: Some(color),
                    opacity: Some(choice.float(2)),
                    emissive: Some(emissive),
                    ..Values::default()
                }
            } else {
                Values {
                    color: Some(color),
                    metalness: Some(choice.float(2)),
                    roughness: Some(choice.float(3)),
                    clearcoat: Some(choice.float(4)),
                    clearcoat_roughness: Some(choice.float(5)),
                    normal: Some(choice.float(6)),
                    emissive: Some(emissive),
                    opacity: None,
                }
            };
            let chosen =
                (2..=6).any(|field| choice.float(field) != 0.0) || color != [0.0; 3] || emissive != [0.0; 3];
            Ok(Choice { factory: choice.text(10).to_owned(), values: chosen.then_some(values) })
        };
        let (count, enabled) = if glass { (1, 3) } else { (3, 5) };
        let channels = (2..2 + count).map(choice).collect::<Result<_, Malformed>>()?;
        Ok((key(state.text(1)), Self { enabled: state.flag(enabled), channels }))
    }
}

/// Material and changes by the name of the section, in upper case.
pub type Sections = HashMap<String, (String, Changes)>;

/// One combination of a version of the car and a livery.
#[derive(Default)]
pub struct Preset {
    pub path: String,
    pub version: String,
    pub design: String,
    pub rim: String,
    /// Designs for whichever rims are on the car.
    pub rim_designs: Vec<String>,
    pub tyre_textures: String,
    pub number: Entry,
    /// `.compatiblepart` files with the design of each, which may be empty.
    pub parts: Vec<(String, String)>,
    /// By material.
    states: HashMap<String, State>,
    /// Names of the slots in use, if a final state says so.
    active: Option<HashSet<String>>,
}

const TOO_MANY: ModelError = ModelError::Unsupported("the car has more liveries than can be shown");

/// Every livery of every version, and which of them `selected` is.
pub fn presets(
    garage: &mut Garage,
    actor: &Actor,
    selected: Option<&str>,
) -> Result<(Vec<Preset>, usize), ModelError> {
    let mut combinations = Vec::new();
    for version in &actor.versions {
        let liveries = garage.load(version, |data| Ok::<_, Malformed>(unique(Message::new(data)?.texts(8))));
        combinations.extend(liveries.unwrap_or_default().into_iter().map(|livery| (version, livery)));
        if combinations.len() > MAX_LIVERIES {
            combinations.truncate(MAX_LIVERIES);
            garage.materials.problem(version, &TOO_MANY);
            break;
        }
    }
    let mut presets: Vec<Preset> = combinations
        .into_iter()
        .filter_map(|(version, livery)| garage.combination(actor, version, &livery))
        .collect();
    if presets.is_empty() {
        if let Some(livery) = actor.liveries.get(MAX_LIVERIES) {
            garage.materials.problem(livery, &TOO_MANY);
        }
        presets
            .extend(actor.liveries.iter().take(MAX_LIVERIES).filter_map(|livery| garage.preset("", livery)));
    }

    let mut index = 0;
    if let Some(path) = selected {
        let known = |presets: &[Preset], version: Option<&str>, livery: &str| {
            presets.iter().position(|preset| {
                key(&preset.path) == key(livery)
                    && version.is_none_or(|version| key(&preset.version) == key(version))
            })
        };
        let found = if path.to_ascii_lowercase().ends_with(".visualcarpreset") {
            known(&presets, None, path).or_else(|| {
                let version = actor.versions.first().map_or("", String::as_str);
                presets.extend(garage.combination(actor, version, path));
                known(&presets, None, path)
            })
        } else {
            let data = garage.library.read(path)?;
            let body = Message::new(&data)?.message(10)?;
            let (version, livery) = (body.text(1), body.text(2));
            if let Some(mut preset) = garage.preset(version, livery) {
                garage.finalize(&mut preset, &data)?;
                match known(&presets, Some(version), livery) {
                    Some(at) => presets[at] = preset,
                    None => presets.push(preset),
                }
            }
            known(&presets, Some(version), livery)
        };
        index = found.ok_or(ModelError::Unsupported("the livery of this preset cannot be read"))?;
    }
    if presets.is_empty() {
        presets.push(Preset::default());
    }
    Ok((presets, index))
}

impl Garage<'_> {
    /// A preset, with the final state the game ships for it if there is one.
    fn combination(&mut self, actor: &Actor, version: &str, livery: &str) -> Option<Preset> {
        let mut preset = self.preset(version, livery)?;
        let path = format!(
            r"{}\presets\{}_{}_{}.carfinalstate",
            actor.folder,
            actor.id,
            stem(version),
            stem(livery)
        );
        let applied = match self.library.read(&path) {
            Err(ModelError::Missing(_)) => Ok(()),
            data => data.and_then(|data| self.finalize(&mut preset, &data)),
        };
        if let Err(error) = applied {
            self.materials.problem(&path, &error);
        }
        Some(preset)
    }

    fn preset(&mut self, version: &str, livery: &str) -> Option<Preset> {
        let library = self.library;
        let mut preset = self.load(livery, |data| {
            let file = Message::new(data)?;
            library.spend(file.ranges(8).chain(file.ranges(9)).count() * library::ENTRY)?;
            let mut states = HashMap::new();
            for (field, glass) in [(8, false), (9, true)] {
                for state in file.messages(field) {
                    let (material, state) = State::parse(&state?, glass)?;
                    states.insert(material, state);
                }
            }
            let parts = file.messages(10).map(|part| {
                let part = part?;
                Ok((part.text(1).to_owned(), part.text(2).to_owned()))
            });
            Ok::<_, ModelError>(Preset {
                path: livery.to_owned(),
                version: version.to_owned(),
                // Still the `.cardesign`.
                design: file.text(5).to_owned(),
                rim_designs: unique(file.texts(6)),
                tyre_textures: file.texts(17).next().unwrap_or("").to_owned(),
                number: Entry::parse(&file)?,
                parts: parts.collect::<Result<_, Malformed>>()?,
                states,
                ..Preset::default()
            })
        })?;
        preset.design = self.load_text(&preset.design, 1).unwrap_or_default();
        if version.is_empty() {
            preset.parts.clear();
            return Some(preset);
        }
        let mechanics = self.load(version, |data| {
            let file = Message::new(data)?;
            let parts = unique(file.texts(9).chain(file.texts(10)));
            Ok::<_, Malformed>((file.text(5).to_owned(), file.number(7), parts))
        });
        let (rim, compound, parts) = mechanics.unwrap_or_default();
        if preset.tyre_textures.is_empty() {
            preset.tyre_textures = self.compound_textures(&rim, compound);
        }
        preset.rim = rim;
        let mut designs: HashMap<_, _> =
            preset.parts.drain(..).map(|(part, design)| (key(&part), design)).collect();
        let designed = parts.into_iter().map(|part| {
            let design = designs.remove(&key(&part)).unwrap_or_default();
            (part, design)
        });
        preset.parts = designed.collect();
        Some(preset)
    }

    /// Tyre textures that go with a compound; empty for the car's usual ones.
    fn compound_textures(&mut self, rim: &str, compound: u64) -> String {
        let tyres = self.load_text(rim, 7).filter(|tyres| !tyres.is_empty());
        let Some(tyres) = tyres else { return String::new() };
        let textures = self.load(&tyres, |data| {
            for entry in Message::new(data)?.messages(3) {
                let entry = entry?;
                if entry.number(1) == compound {
                    return Ok(entry.text(2).to_owned());
                }
            }
            Ok::<_, Malformed>(String::new())
        });
        textures.unwrap_or_default()
    }

    /// All tyres share one material; the make shows in its textures.
    pub fn tyres(&mut self, preset: &Preset, usual: &str) -> Changes {
        let path = if preset.tyre_textures.is_empty() { usual } else { &preset.tyre_textures };
        if path.is_empty() {
            return Changes::default();
        }
        let textures = self.load(path, |data| {
            let file = Message::new(data)?;
            let slots = [
                (5, "Base_BaseColorMap"),
                (6, "Base_NormalMap"),
                (7, "Base_AmbientOcclusionMap"),
                (8, "Base_ClearCoatNormalMap"),
            ];
            let slots = slots.into_iter().map(|(field, slot)| (slot, file.text(field).to_owned()));
            Ok::<_, Malformed>(slots.filter(|(_, texture)| !texture.is_empty()).collect())
        });
        Changes { variables: Vec::new(), textures: textures.unwrap_or_default() }
    }

    /// Overlays what a `.carfinalstate` says on a preset.
    fn finalize(&self, preset: &mut Preset, data: &[u8]) -> Result<(), ModelError> {
        let file = Message::new(data)?;
        let mut active = HashSet::new();
        let (mut parts, mut known) = (Vec::new(), HashSet::new());
        let mut rim_designs = Vec::new();
        for field in [10, 20, 30] {
            for group in file.messages(field) {
                let group = group?;
                for (field, glass) in [(3, false), (4, true)] {
                    self.library.spend(group.ranges(field).count() * library::ENTRY)?;
                    for entry in group.messages(field) {
                        let entry = entry?;
                        active.insert(entry.text(1).to_owned());
                        let (material, state) = State::parse(&entry.message(2)?, glass)?;
                        // An empty state only says that the slot is in use.
                        let chosen = |choice: &Choice| !choice.factory.is_empty() || choice.values.is_some();
                        if state.channels.iter().any(chosen) {
                            preset.states.insert(material, state);
                        }
                    }
                }
                let (path, design) = (group.text(1).to_owned(), group.text(2).to_owned());
                match field {
                    20 => {
                        preset.rim = path;
                        rim_designs.push(design);
                    }
                    30 if known.insert(key(&path)) => parts.push((path, design)),
                    _ => {}
                }
            }
        }
        // The last one goes with the rims, and all of them count more than the ones of the livery.
        rim_designs.reverse();
        rim_designs.append(&mut preset.rim_designs);
        preset.rim_designs = rim_designs;
        preset.parts = parts;
        preset.active = Some(active);
        Ok(())
    }

    pub fn design(&mut self, path: &str) -> Rc<Design> {
        if path.is_empty() {
            return Default::default();
        }
        if let Some(design) = self.designs.get(&key(path)) {
            return design.clone();
        }
        let library = self.library;
        let design = Rc::new(self.load(path, |data| Design::parse(data, library)).unwrap_or_default());
        self.designs.insert(key(path), design.clone());
        design
    }

    fn factory_paint(&mut self, path: &str, glass: bool) -> Values {
        if let Some(paint) = self.paints.get(&key(path)) {
            return paint.clone();
        }
        let paint = self.load(path, |data| Values::factory(data, glass)).unwrap_or_default();
        self.paints.insert(key(path), paint.clone());
        paint
    }

    /// Material and changes for every section that the designs cover. Later designs count more.
    pub fn sections(&mut self, preset: &Preset, designs: &[&Design]) -> Result<Sections, ModelError> {
        let cost = designs.iter().map(|design| design.size + design.slots.len() * library::ENTRY);
        self.library.spend(cost.sum())?;
        let mut sections = Sections::new();
        let slots: HashMap<String, &Slot> = designs
            .iter()
            .flat_map(|design| &design.slots)
            .filter(|slot| !slot.material.is_empty())
            .map(|slot| (key(&slot.material), slot))
            .collect();
        for design in designs {
            for (section, slot) in slots_in_use(design, preset) {
                let mut changes = Changes::default();
                for channel in 0..slot.channels.len() {
                    let paint = self.paint(preset, &slots, &slot.material, channel, 0);
                    self.apply(&paint, slot, channel, &mut changes);
                }
                sections.insert(section.to_owned(), (slot.material.clone(), changes));
            }
        }
        Ok(sections)
    }

    /// The paint a livery puts on a channel of a material.
    fn paint(
        &mut self,
        preset: &Preset,
        slots: &HashMap<String, &Slot>,
        material: &str,
        channel: usize,
        depth: usize,
    ) -> Values {
        let slot = slots.get(&key(material)).copied();
        let rule = slot.and_then(|slot| slot.channels.get(channel));
        if let Some(rule) = rule.filter(|rule| rule.mode == INHERIT) {
            let (from, channel) = &rule.from;
            if from.is_empty() || depth == MAX_INHERITED {
                return Values::default();
            }
            let paint = self.paint(preset, slots, from, *channel, depth + 1);
            let own = self.unpainted(from, *channel, slot.is_some_and(|slot| slot.glass));
            return paint.only(&rule.inherited, &own);
        }
        let glass = slot.is_some_and(|slot| slot.glass);
        let choice = preset.states.get(&key(material)).and_then(|state| state.channels.get(channel));
        if let Some(choice) = choice.filter(|choice| !choice.factory.is_empty()) {
            return self.factory_paint(&choice.factory, glass);
        }
        let mode = rule.map_or(0, |rule| rule.mode);
        if !matches!(mode, FACTORY | FACTORY_OR_FREE) {
            return Values::default();
        }
        if let Some(values) = choice.and_then(|choice| choice.values.clone()) {
            return values;
        }
        // The game starts with the first colour on offer.
        match slot.and_then(|slot| slot.colors.first()) {
            Some(color) => self.factory_paint(color, glass),
            None => Values::default(),
        }
    }

    /// The values a material has by itself.
    fn unpainted(&mut self, material: &str, channel: usize, glass: bool) -> Values {
        let source = self.materials.source(material);
        let prefix = if glass { "" } else { CHANNELS[channel] };
        let number = |name: &str| source.variable(&format!("{prefix}{name}")).map(|value| value[0]);
        let color = |name: &str| source.variable(&format!("{prefix}{name}")).map(|[r, g, b, _]| [r, g, b]);
        Values {
            color: color("Basecolor"),
            metalness: number("Metalness"),
            roughness: number("Roughness"),
            clearcoat: number("ClearCoat"),
            clearcoat_roughness: number("ClearCoatRoughness"),
            normal: number("NormalScale"),
            emissive: color("EmissiveColor"),
            opacity: number("OpacityOverride"),
        }
    }

    fn apply(&mut self, paint: &Values, slot: &Slot, channel: usize, changes: &mut Changes) {
        let source = self.materials.source(&slot.material);
        let prefix = if slot.glass { "" } else { CHANNELS[channel] };
        for (name, color) in [("Basecolor", paint.color), ("EmissiveColor", paint.emissive)] {
            let name = format!("{prefix}{name}");
            if let Some([r, g, b]) = color {
                let alpha = source.variable(&name).map_or(0.0, |value| value[3]);
                changes.variables.push((name, [r, g, b, alpha]));
            }
        }
        let numbers = [
            ("Metalness", paint.metalness),
            ("Roughness", paint.roughness),
            ("ClearCoat", paint.clearcoat),
            ("ClearCoatRoughness", paint.clearcoat_roughness),
            ("NormalScale", paint.normal),
            ("OpacityOverride", paint.opacity),
        ];
        for (name, number) in numbers {
            if let Some(number) = number {
                changes.variables.push((format!("{prefix}{name}"), [number, 0.0, 0.0, 0.0]));
            }
        }
    }
}

/// The slot that decides about each section.
fn slots_in_use<'a>(design: &'a Design, preset: &Preset) -> HashMap<&'a str, &'a Slot> {
    let mut chosen: HashMap<&str, (u8, &Slot)> = HashMap::new();
    for slot in &design.slots {
        let used = match &preset.active {
            Some(active) => active.contains(&slot.name),
            None => {
                let state = preset.states.get(&key(&slot.material));
                !slot.optional || state.is_some_and(|state| state.enabled)
            }
        };
        let rank = match (used, slot.optional) {
            (true, true) => 3,
            (true, false) => 2,
            (false, false) => 1,
            (false, true) => continue,
        };
        let entry = chosen.entry(&slot.section).or_insert((rank, slot));
        if rank > entry.0 {
            *entry = (rank, slot);
        }
    }
    chosen.into_iter().map(|(section, (_, slot))| (section, slot)).collect()
}
