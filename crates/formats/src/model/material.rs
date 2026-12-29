//! `.material` files: inheritance, and what the game's shaders make of their variables.
//!
//! The vehicle and track shaders share one scheme. A base layer is covered by up to three more,
//! red, green and blue, named after the splat map channel that says how much of them shows. For
//! every property a layer may replace what is below it, multiply it or leave it alone. A property
//! comes from a constant, a texture, or their product. Glass and simple materials have the base
//! layer only, under names without the `Base_` prefix.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use serde::Serialize;

use super::library::Library;
use super::message::Message;
use super::{ModelError, key, stem};
use crate::wire::Malformed;

/// Far more than any material has.
const MAX_ANCESTORS: usize = 16;
/// Nobody reads a longer list.
const MAX_PROBLEMS: usize = 100;
/// What a finished material costs, besides the names in its file.
const MATERIAL: usize = 16 << 10;

#[derive(Debug, Serialize)]
pub struct Material {
    pub name: String,
    /// The game's name for the shader.
    pub shader: String,
    pub alpha: Alpha,
    /// Pixels with less opacity are left out; only with [`Alpha::Mask`], which goes by the opacity
    /// of the base layer alone.
    pub cutoff: f32,
    /// Opacity of the whole material, whatever the layers say.
    pub opacity: Option<f32>,
    /// How much of the ambient occlusion counts.
    pub occlusion: f32,
    pub double_sided: bool,
    /// Among blended materials, higher numbers are drawn later.
    pub order: i32,
    pub base: Surface,
    pub splat: Option<Splat>,
    pub layers: Vec<Layer>,
    pub glass: Option<Glass>,
    /// Ambient occlusion from this component of the vertex colour, times the factor.
    pub vertex_occlusion: Option<(u8, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Alpha {
    Opaque,
    Mask,
    Blend,
}

/// Properties of the base layer. Colours are linear.
#[derive(Debug, Serialize)]
pub struct Surface {
    pub color: Color,
    /// Replaces the alpha of `color`.
    pub opacity: Option<Value>,
    pub normal: Option<Normal>,
    pub roughness: Value,
    pub metalness: Value,
    pub occlusion: Value,
    /// Reflectance at normal incidence is `0.16 * reflectance²`.
    pub reflectance: Value,
    pub clearcoat: Value,
    pub clearcoat_roughness: Value,
    pub clearcoat_normal: Option<Normal>,
    pub emissive: Option<Color>,
}

/// `factor`, times the texture when there is one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Color {
    pub factor: [f32; 4],
    pub map: Option<Map>,
}

/// `offset + scale * red channel`, or just `offset` without a texture.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Value {
    pub offset: f32,
    pub scale: f32,
    pub map: Option<Map>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Normal {
    pub map: Map,
    pub scale: f32,
    /// The texture has X and Y only.
    pub packed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Map {
    pub texture: String,
    /// Texture coordinate set.
    pub uv: u8,
    /// `u' = m0 u + m1 v + m2`, `v' = m3 u + m4 v + m5`
    pub transform: [f32; 6],
}

/// How much of the red, green and blue layers shows.
#[derive(Debug, Serialize)]
pub struct Splat {
    pub map: Option<Map>,
    /// Used without a texture.
    pub constant: [f32; 3],
    /// Adds the vertex colour.
    pub vertex: bool,
    /// Texture values below this count as zero.
    pub threshold: f32,
}

#[derive(Debug, Serialize)]
pub struct Layer {
    /// Component of the splat weights: 0 red, 1 green, 2 blue.
    pub channel: usize,
    pub color: Option<Edit<Color>>,
    pub roughness: Option<Edit<Value>>,
    pub metalness: Option<Edit<Value>>,
    pub occlusion: Option<Edit<Value>>,
    pub reflectance: Option<Edit<Value>>,
    pub clearcoat: Option<Edit<Value>>,
    pub clearcoat_roughness: Option<Edit<Value>>,
    pub emissive: Option<Edit<Color>>,
    /// Bends the normals below it.
    pub normal: Option<Normal>,
    pub clearcoat_normal: Option<Normal>,
}

/// What a layer does to a property of the layers below it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Edit<T> {
    pub op: Op,
    pub value: T,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Replace,
    Multiply,
    Add,
}

#[derive(Debug, Serialize)]
pub struct Glass {
    /// How much more opaque the glass gets where it is seen at an angle.
    pub edge: f32,
}

/// A material file with everything it inherits.
#[derive(Debug, Clone, Default)]
pub struct Source {
    shader: String,
    blend: u64,
    cull: u64,
    /// Opacity scale and cutoff, for alpha to coverage and for alpha test.
    coverage: [f32; 2],
    test: [f32; 2],
    order: i32,
    variables: HashMap<String, [f32; 4]>,
    /// Slots without a texture have an empty path.
    textures: HashMap<String, String>,
    /// Bytes in the file and the ones it inherits from.
    size: usize,
}

impl Source {
    fn load(library: &Library, path: &str) -> Result<Self, ModelError> {
        Self::load_descendant(library, path, &mut Vec::new())
    }

    fn load_descendant(
        library: &Library,
        path: &str,
        descendants: &mut Vec<String>,
    ) -> Result<Self, ModelError> {
        let data = library.read(path)?;
        let file = Message::new(&data)?;
        let mut source = Self {
            shader: file.text(1).to_owned(),
            blend: file.number(2),
            cull: file.number(6),
            coverage: [file.float(9), file.float(10)],
            test: [file.float(110), file.float(111)],
            order: file.number(18) as i32,
            size: data.len(),
            ..Self::default()
        };
        for entry in file.messages(4) {
            let entry = entry?;
            source.variables.insert(entry.text(1).to_owned(), variable(&entry.message(2)?)?);
        }
        for entry in file.messages(5) {
            let entry = entry?;
            source.textures.insert(entry.text(1).to_owned(), entry.message(2)?.text(2).to_owned());
        }

        // A few materials name themselves as their parent.
        let parent = file.text(20);
        descendants.push(key(path));
        if parent.is_empty() || descendants.contains(&key(parent)) || descendants.len() == MAX_ANCESTORS {
            return Ok(source);
        }
        let parent = Self::load_descendant(library, parent, descendants)?;
        source.size += parent.size;
        // Only what the file declares as overridden is its own; it keeps stale copies of the rest.
        inherit(&mut source.variables, parent.variables, &overridden(&file, 21)?);
        inherit(&mut source.textures, parent.textures, &overridden(&file, 22)?);
        Ok(source)
    }

    pub fn is_tyre(&self) -> bool {
        self.shader == "VehicleTyre"
    }

    pub fn variable(&self, name: &str) -> Option<[f32; 4]> {
        self.variables.get(name).copied()
    }
}

fn variable(value: &Message) -> Result<[f32; 4], Malformed> {
    if value.has(1) {
        return Ok([value.float(1), 0.0, 0.0, 0.0]);
    }
    let vector = (2..=4).find(|&number| value.has(number));
    vector.map_or(Ok([0.0; 4]), |number| value.vector(number))
}

fn overridden<'a>(file: &Message<'a>, number: u32) -> Result<HashSet<&'a str>, Malformed> {
    let mut names = HashSet::new();
    for entry in file.messages(number) {
        let entry = entry?;
        if entry.flag(2) {
            names.insert(entry.text(1));
        }
    }
    Ok(names)
}

fn inherit<T>(own: &mut HashMap<String, T>, parent: HashMap<String, T>, overridden: &HashSet<&str>) {
    for (name, value) in parent {
        if !overridden.contains(name.as_str()) || !own.contains_key(&name) {
            own.insert(name, value);
        }
    }
}

/// Changes that a car makes to a material.
#[derive(Debug, Clone, Default)]
pub struct Changes {
    pub variables: Vec<(String, [f32; 4])>,
    pub textures: Vec<(&'static str, String)>,
}

/// Identifies a material with its changes.
type Look = (String, Vec<(String, [u32; 4])>, Vec<(&'static str, String)>);

/// The materials of a scene, each built once.
pub struct Materials<'a> {
    library: &'a Library<'a>,
    sources: HashMap<String, Rc<Source>>,
    looks: HashMap<Look, usize>,
    materials: Vec<Material>,
    problems: Vec<String>,
}

impl<'a> Materials<'a> {
    pub fn new(library: &'a Library<'a>) -> Self {
        Self {
            library,
            sources: HashMap::new(),
            looks: HashMap::new(),
            materials: Vec::new(),
            problems: Vec::new(),
        }
    }

    pub fn finish(self) -> (Vec<Material>, Vec<String>) {
        (self.materials, self.problems)
    }

    pub fn problem(&mut self, path: &str, error: &ModelError) {
        if self.problems.len() == MAX_PROBLEMS {
            return;
        }
        let text = match error {
            ModelError::Missing(_) => error.to_string(),
            _ => format!("{path}: {error}"),
        };
        if !self.problems.contains(&text) {
            self.problems.push(text);
        }
    }

    /// The material file at `path`; a plain grey one if it cannot be read.
    pub fn source(&mut self, path: &str) -> Rc<Source> {
        let key = key(path);
        if let Some(source) = self.sources.get(&key) {
            return source.clone();
        }
        let source = Source::load(self.library, path).unwrap_or_else(|error| {
            // A section without a material is no damage.
            if !path.is_empty() {
                self.problem(path, &error);
            }
            let variables =
                [("Basecolor", 0.2), ("Roughness", 0.6), ("Reflectance", 0.5), ("AmbientOcclusion", 1.0)];
            Source {
                shader: "DefaultMaterial".to_owned(),
                variables: variables.map(|(name, value)| (name.to_owned(), [value; 4])).into(),
                ..Source::default()
            }
        });
        let source = Rc::new(source);
        self.sources.insert(key, source.clone());
        source
    }

    /// Index of an unchanged material.
    pub fn plain(&mut self, path: &str) -> Result<usize, ModelError> {
        self.changed(path, &Changes::default())
    }

    pub fn changed(&mut self, path: &str, changes: &Changes) -> Result<usize, ModelError> {
        let variables = changes.variables.iter().map(|(name, value)| (name.clone(), value.map(f32::to_bits)));
        let look = (key(path), variables.collect(), changes.textures.clone());
        if let Some(&index) = self.looks.get(&look) {
            return Ok(index);
        }
        let source = self.source(path);
        self.library.spend(MATERIAL + source.size)?;
        self.materials.push(Reader { source: &source, changes }.material(stem(path)));
        let index = self.materials.len() - 1;
        self.looks.insert(look, index);
        Ok(index)
    }
}

/// Reads the variables of a material the way its shader does.
struct Reader<'a> {
    source: &'a Source,
    changes: &'a Changes,
}

impl Reader<'_> {
    fn optional(&self, name: &str) -> Option<[f32; 4]> {
        let changed = self.changes.variables.iter().find(|change| change.0 == name);
        changed.map(|change| change.1).or_else(|| self.source.variable(name))
    }

    fn vector(&self, name: &str) -> [f32; 4] {
        self.optional(name).unwrap_or_default()
    }

    fn float(&self, name: &str) -> f32 {
        self.vector(name)[0]
    }

    fn flag(&self, name: &str) -> bool {
        self.float(name) != 0.0
    }

    fn texture(&self, name: &str) -> Option<&str> {
        let changed = self.changes.textures.iter().find(|change| change.0 == name);
        let path = changed.map(|change| &change.1).or_else(|| self.source.textures.get(name))?;
        (!path.is_empty()).then_some(path)
    }

    fn material(&self, name: &str) -> Material {
        let shader = self.source.shader.as_str();
        let glass = shader.contains("Glass") || matches!(shader, "VehicleWindshield" | "VehicleWindow");
        let simple = glass
            || matches!(
                shader,
                "DefaultMaterial"
                    | "DefaultTranslucent"
                    | "Grass"
                    | "Subsurface"
                    | "CrossImpostor"
                    | "Impostor"
                    | "TerrainNew"
                    | "WaterStripe"
            );
        let base = Names { layer: if simple { "" } else { "Base" }, source: self };
        let global = if simple { "" } else { "Global_" };
        let opaque = self.flag(&format!("{global}UseOpacityOverride"));
        let mut surface = base.surface();
        // Lamps, displays' LEDs and glowing discs are switched on by the running game.
        if glass || matches!(shader, "VehicleLight" | "VehicleLed" | "VehicleDisc") {
            surface.emissive = None;
        }
        if glass {
            // A second reflection on top of the glass itself, which is what clear coat is.
            surface.clearcoat = Value::constant(self.float("SecondSpecularLobe_Intensity"));
            surface.clearcoat_roughness = Value::constant(self.float("SecondSpecularLobe_Roughness"));
        }

        let (alpha, [scale, cutoff]) = match self.source.blend {
            0 => (Alpha::Opaque, [1.0, 0.0]),
            1 => (Alpha::Mask, self.source.coverage),
            4 => (Alpha::Mask, self.source.test),
            _ => (Alpha::Blend, [1.0, 0.0]),
        };
        let (splat, layers) = if simple { (None, Vec::new()) } else { self.layers(&mut surface, alpha) };
        // Coverage grows with opacity, so half of it is where the edge is.
        let cutoff = if self.source.blend == 1 { cutoff.max(0.5) } else { cutoff };
        let occlusion = self.flag("Vertex_UseVertexAmbientOcclusion").then(|| {
            let channel = self.float("Vertex_AmbientOcclusionChannel").clamp(0.0, 3.0);
            (channel as u8, self.float("Vertex_AmbientOcclusionIntensity"))
        });
        Material {
            name: name.to_owned(),
            shader: shader.to_owned(),
            alpha,
            cutoff: if scale > 0.0 { cutoff / scale } else { cutoff },
            opacity: opaque.then(|| self.float(&format!("{global}OpacityOverride"))),
            occlusion: self.optional("Global_AmbientOcclusionLevel").map_or(1.0, |level| level[0]),
            double_sided: self.source.cull == 2,
            order: self.source.order,
            base: surface,
            splat,
            layers,
            glass: glass.then(|| Glass { edge: self.float("EdgeThickness") }),
            vertex_occlusion: occlusion,
        }
    }

    /// The layers over the base. A layer that covers everything is worked into `base` instead.
    fn layers(&self, base: &mut Surface, alpha: Alpha) -> (Option<Splat>, Vec<Layer>) {
        let constant = self.flag("Splatmap_UseConstant");
        let texture =
            self.texture("SpatMap").filter(|_| !constant && !self.flag("Splatmap_UseVertexInsteadOfTexture"));
        let map = texture.map(|texture| {
            let [x, y, ..] = self.vector("Splatmap_UVscale");
            let [x, y] = if x == 0.0 && y == 0.0 { [1.0; 2] } else { [x, y] };
            Map { texture: texture.to_owned(), uv: 0, transform: [x, 0.0, 0.0, 0.0, y, 0.0] }
        });
        let vertex = if constant || map.is_some() { self.flag("Splatmap_AddVertexColor") } else { true };
        let threshold =
            if self.flag("Splatmap_Tighten") { self.float("Splatmap_TightenAmount") * 0.5 } else { 0.0 };
        let [red, green, blue, _] = if constant {
            self.vector("Splatmap_Constant").map(|weight| weight.clamp(0.0, 1.0))
        } else {
            [0.0; 4]
        };
        let weights = [red, green, blue];

        let mut layers: Vec<Layer> = Vec::new();
        for (channel, name) in ["Red", "Green", "Blue"].into_iter().enumerate() {
            let fixed = (constant && !vertex).then_some(weights[channel]);
            if !self.flag(&format!("{name}_Enable")) || fixed == Some(0.0) {
                continue;
            }
            let mut layer = Names { layer: name, source: self }.layer(channel);
            if fixed == Some(1.0) && layers.is_empty() {
                layer.cover(base, alpha);
            }
            if !layer.is_empty() {
                layers.push(layer);
            }
        }
        let splat = (!layers.is_empty()).then_some(Splat { map, constant: weights, vertex, threshold });
        (splat, layers)
    }
}

impl Layer {
    fn cover(&mut self, base: &mut Surface, alpha: Alpha) {
        fn replace<T>(edit: &mut Option<Edit<T>>, below: &mut T) {
            if let Some(Edit { value, .. }) = edit.take_if(|edit| edit.op == Op::Replace) {
                *below = value;
            }
        }
        // A mask needs the opacity of the base, which may be part of its colour texture.
        if alpha != Alpha::Mask || base.opacity.is_some() {
            if alpha != Alpha::Mask && self.color.as_ref().is_some_and(|edit| edit.op == Op::Replace) {
                base.opacity = None;
            }
            replace(&mut self.color, &mut base.color);
        }
        replace(&mut self.roughness, &mut base.roughness);
        replace(&mut self.metalness, &mut base.metalness);
        replace(&mut self.occlusion, &mut base.occlusion);
        replace(&mut self.reflectance, &mut base.reflectance);
        replace(&mut self.clearcoat, &mut base.clearcoat);
        replace(&mut self.clearcoat_roughness, &mut base.clearcoat_roughness);
        if base.normal.is_none() {
            base.normal = self.normal.take();
        }
        if base.clearcoat_normal.is_none() {
            base.clearcoat_normal = self.clearcoat_normal.take();
        }
    }

    fn is_empty(&self) -> bool {
        self.color.is_none()
            && self.roughness.is_none()
            && self.metalness.is_none()
            && self.occlusion.is_none()
            && self.reflectance.is_none()
            && self.clearcoat.is_none()
            && self.clearcoat_roughness.is_none()
            && self.emissive.is_none()
            && self.normal.is_none()
            && self.clearcoat_normal.is_none()
    }
}

/// The variables of one layer.
struct Names<'a> {
    /// `Base`, `Red`, `Green`, `Blue`, or nothing for simple materials.
    layer: &'static str,
    source: &'a Reader<'a>,
}

impl Names<'_> {
    fn name(&self, name: &str) -> String {
        if self.layer.is_empty() { name.to_owned() } else { format!("{}_{name}", self.layer) }
    }

    fn flag(&self, name: &str) -> bool {
        self.source.flag(&self.name(name))
    }

    fn float(&self, name: &str) -> f32 {
        self.source.float(&self.name(name))
    }

    /// Whether the constant multiplies the texture instead of being replaced by it.
    fn modulated(&self, property: &str) -> bool {
        self.source.flag(&format!("Modulation_{}{property}", self.layer))
    }

    fn map(&self, property: &str, slot: &str, coordinates: &str) -> Option<Map> {
        if !self.flag(&format!("Has{property}Map")) {
            return None;
        }
        let texture = self.source.texture(slot)?.to_owned();
        let channel = |name: &str| self.float(name).clamp(0.0, 3.0) as u8;
        if self.flag(&format!("Custom{coordinates}UV")) {
            let [x, y, ..] = self.source.vector(&self.name(&format!("UVscale{coordinates}")));
            let uv = channel(&format!("UVchannel{coordinates}"));
            return Some(Map { texture, uv, transform: [x, 0.0, 0.0, 0.0, y, 0.0] });
        }
        let [x, y, ..] = self.source.vector(&self.name("UVscale"));
        let [x, y] = if x == 0.0 && y == 0.0 { [1.0; 2] } else { [x, y] };
        let angle = if self.flag("RotateUV") { self.float("UVRotationAngle").to_radians() } else { 0.0 };
        let (sin, cos) = angle.sin_cos();
        let [left, top, ..] = self.source.vector(&self.name("UVoffset"));
        let transform = [x * cos, y * sin, left, -x * sin, y * cos, top];
        Some(Map { texture, uv: channel("UVchannel"), transform })
    }

    fn color(&self) -> Color {
        let slot = if self.layer.is_empty() { "txDiffuse".to_owned() } else { self.name("BaseColorMap") };
        let map = self.map("BaseColor", &slot, "");
        let factor = self.source.vector(&self.name("Basecolor"));
        let factor = if map.is_some() && !self.modulated("BaseColor") { [1.0; 4] } else { factor };
        Color { factor, map }
    }

    fn opacity(&self, color: &Color) -> Option<Value> {
        let map = self.map("Opacity", &self.name("OpacityMap"), "Opacity")?;
        let scale = if self.modulated("BaseColor") { color.factor[3] } else { 1.0 };
        Some(Value { offset: 0.0, scale, map: Some(map) })
    }

    fn normal(&self, prefix: &str) -> Option<Normal> {
        let property = format!("{prefix}Normal");
        let scale = self.float(&format!("{property}Scale"));
        let map = self.map(&property, &self.name(&format!("{property}Map")), &property)?;
        let packed = self.flag(&format!("{prefix}PackedNormal"));
        (scale != 0.0).then_some(Normal { map, scale, packed })
    }

    fn value(&self, property: &str, coordinates: &str) -> Value {
        let constant = self.float(property);
        let Some(map) = self.map(property, &self.name(&format!("{property}Map")), coordinates) else {
            return Value::constant(constant);
        };
        let (offset, scale) = match property {
            // Mixed in by the constant instead of multiplied, except in simple shaders.
            "AmbientOcclusion" if !self.layer.is_empty() => (1.0 - constant, constant),
            "Metalness" if !self.layer.is_empty() && self.modulated(property) => (1.0 - constant, constant),
            "AmbientOcclusion" => (0.0, constant),
            _ if self.modulated(property) => (0.0, constant),
            _ => (0.0, 1.0),
        };
        Value { offset, scale, map: Some(map) }
    }

    fn emissive(&self) -> Option<Color> {
        let intensity = self.float("EmissiveIntensity");
        let color = if self.flag("EmissiveIsBaseColorAndEmissiveMapMasks") {
            self.color()
        } else {
            let map = self.map("Emissive", &self.name("EmissiveMap"), "");
            let factor = self.source.vector(&self.name("EmissiveColor"));
            Color {
                factor: if map.is_some() && !self.modulated("Emissive") { [1.0; 4] } else { factor },
                map,
            }
        };
        let factor = color.factor.map(|component| component * intensity);
        (factor[..3] != [0.0; 3]).then_some(Color { factor, map: color.map })
    }

    fn surface(&self) -> Surface {
        let color = self.color();
        Surface {
            opacity: self.opacity(&color),
            color,
            normal: self.normal(""),
            roughness: self.value("Roughness", "Pbr"),
            metalness: self.value("Metalness", "Pbr"),
            occlusion: self.value("AmbientOcclusion", "Pbr"),
            reflectance: self.value("Reflectance", "Pbr"),
            clearcoat: self.value("ClearCoat", "ClearCoat"),
            clearcoat_roughness: self.value("ClearCoatRoughness", "ClearCoatRoughness"),
            clearcoat_normal: self.normal("ClearCoat"),
            emissive: self.emissive(),
        }
    }

    fn layer(&self, channel: usize) -> Layer {
        // Track shaders have no such switches: their layers cover what is below.
        let explicit =
            self.source.source.variables.contains_key(&format!("{}OverrideReplace_BaseColor", self.layer));
        let adds = self.source.flag(&format!("{}OverrideCombine_AdditiveRoughness", self.layer));
        let op = |property: &str| {
            let is = |kind: &str| self.source.flag(&format!("{}Override{kind}_{property}", self.layer));
            if !explicit {
                let multiplies = property == "BaseColor" && self.source.flag("Splatmap_MultiplyBaseColor");
                Some(if multiplies { Op::Multiply } else { Op::Replace })
            } else if is("Replace") {
                Some(Op::Replace)
            } else if property == "Roughness" && adds {
                Some(Op::Add)
            } else {
                is("Multiply").then_some(Op::Multiply)
            }
        };
        let edit = |property: &str, coordinates: &str| {
            op(property).map(|op| Edit { op, value: self.value(property, coordinates) })
        };
        let bends = |property: &str| {
            !explicit || self.source.flag(&format!("{}OverrideCombine_{property}", self.layer))
        };
        Layer {
            channel,
            color: op("BaseColor").map(|op| Edit { op, value: self.color() }),
            roughness: edit("Roughness", "Pbr"),
            metalness: edit("Metalness", "Pbr"),
            occlusion: edit("AmbientOcclusion", "Pbr"),
            reflectance: edit("Reflectance", "Pbr"),
            clearcoat: edit("ClearCoat", "ClearCoat"),
            clearcoat_roughness: edit("ClearCoatRoughness", "ClearCoatRoughness"),
            emissive: op("Emissive").and_then(|op| self.emissive().map(|value| Edit { op, value })),
            normal: bends("Normal").then(|| self.normal("")).flatten(),
            clearcoat_normal: bends("ClearCoatNormal").then(|| self.normal("ClearCoat")).flatten(),
        }
    }
}

impl Value {
    fn constant(offset: f32) -> Self {
        Self { offset, scale: 0.0, map: None }
    }
}
