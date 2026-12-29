//! Cars: which meshes make up a car, where they go, and what a livery changes.
//!
//! The `.actor` lists the meshes. A mechanical preset is a version of the car: it adds parts and
//! names the rims. A visual preset is a livery: it picks a `.design`, whose slots replace the
//! materials of sections, and the colours for the channels a slot leaves open. A final state is one
//! combination of both, worked out by the game's authors; where there is one, it decides which
//! slots are in use.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::library::{self, Library};
use super::livery::{Design, Preset, Sections, Values, presets};
use super::material::{Changes, Materials};
use super::mesh::Mesh;
use super::message::Message;
use super::numbers::{Number, Places};
use super::{Files, Livery, ModelError, Part, Rim, Scene, Shadow, Shown, key, outlines, stem, unique};
use crate::wire::Malformed;

/// Field of the car in an `.actor`.
pub const CAR: u32 = 103;
/// Field of the mesh in an `.actor`.
pub const STATIC_MESH: u32 = 100;

/// Field of the body in `BaseMeshes`. It holds a path, the others a message.
const BODY: u32 = 1;
const INTERIOR: u32 = 10;
/// The other meshes a parked car shows, with the bone whose replacement removes them. Belts and nets
/// are the ones for an empty seat; rims and tyres are in [`WHEELS`].
const FIXED: [(u32, &str); 20] = [
    (INTERIOR, ""),
    (11, "STEER_BASE"),
    (22, "SEATBELT_OFF"),
    (24, "SEATBELT_OFF"),
    (25, ""),
    (26, "PLATE_F"),
    (27, "PLATE_R"),
    (30, "DISC_LF"),
    (31, "DISC_RF"),
    (32, "DISC_LR"),
    (33, "DISC_RR"),
    (34, ""),
    (35, "SUSP_LF"),
    (36, "SUSP_RF"),
    (37, "SUSP_LR"),
    (38, "SUSP_RR"),
    (39, ""),
    (40, ""),
    (41, ""),
    (42, ""),
];

struct Wheel {
    /// Fields in `BaseMeshes`.
    tyre: u32,
    rim: u32,
    tyre_bone: &'static str,
    rim_bone: &'static str,
    left: bool,
}

/// Front left, front right, rear left, rear right.
const WHEELS: [Wheel; 4] = [
    Wheel { tyre: 2, rim: 6, tyre_bone: "TYRE_LF", rim_bone: "WHEEL_LF", left: true },
    Wheel { tyre: 3, rim: 7, tyre_bone: "TYRE_RF", rim_bone: "WHEEL_RF", left: false },
    Wheel { tyre: 4, rim: 8, tyre_bone: "TYRE_LR", rim_bone: "WHEEL_LR", left: true },
    Wheel { tyre: 5, rim: 9, tyre_bone: "TYRE_RR", rim_bone: "WHEEL_RR", left: false },
];

/// Bones above each other; far more than any car has.
const MAX_DEPTH: usize = 128;

/// The actor of the car whose folder a preset is in.
pub fn actor_of(preset: &str) -> Result<String, ModelError> {
    let path = preset.replace('/', "\\");
    let folders: Vec<&str> = path.split('\\').collect();
    let cars = folders.iter().position(|folder| folder.eq_ignore_ascii_case("cars"));
    let car = cars.filter(|&at| at + 2 < folders.len()).map(|at| at + 1);
    let car = car.ok_or(ModelError::Unsupported("the preset is not in the folder of a car"))?;
    Ok(format!("{}\\{}.actor", folders[..=car].join("\\"), folders[car]))
}

/// Column-major matrices for column vectors.
pub type Matrix = [f32; 16];

/// Applies `inner` first.
pub fn compose(outer: &Matrix, inner: &Matrix) -> Matrix {
    std::array::from_fn(|at| {
        let (column, row) = (at / 4 * 4, at % 4);
        (0..4).map(|k| outer[k * 4 + row] * inner[column + k]).sum()
    })
}

/// Placement from position, rotation about X, then Y, then Z in degrees, and scale.
pub fn transform([position, rotation, scale]: &[[f32; 3]; 3]) -> Matrix {
    let [x, y, z] = *position;
    let [(sx, cx), (sy, cy), (sz, cz)] = rotation.map(|angle| angle.to_radians().sin_cos());
    // Transforms that nobody filled in are all zero.
    let [a, b, c] = scale.map(|scale| if scale == 0.0 { 1.0 } else { scale });
    #[rustfmt::skip]
    let matrix = [
        a * cy * cz, a * cy * sz, -a * sy, 0.0,
        b * (sx * sy * cz - cx * sz), b * (sx * sy * sz + cx * cz), b * sx * cy, 0.0,
        c * (cx * sy * cz + sx * sz), c * (cx * sy * sz - sx * cz), c * cx * cy, 0.0,
        x, y, z, 1.0,
    ];
    matrix
}

/// The placement in a `TransformData` message.
fn placement(message: &Message) -> Result<Matrix, Malformed> {
    Ok(transform(&[message.vector(1)?, message.vector(2)?, message.vector(3)?]))
}

fn shifted(x: f32) -> Matrix {
    let mut matrix = super::IDENTITY;
    matrix[12] = x;
    matrix
}

/// The game has one tyre mesh for both sides and turns it around on the right.
const TURNED: Matrix = [-1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// A mesh hung on a bone.
struct Attachment {
    mesh: String,
    bone: String,
    transform: Matrix,
}

/// What the `.actor` says.
pub struct Actor {
    /// `content\cars\<id>`
    pub folder: String,
    pub id: String,
    body: String,
    fixed: Vec<(u32, Attachment)>,
    tyres: [Option<Attachment>; 4],
    rims: [Option<Attachment>; 4],
    tyre_textures: String,
    rim_options: Vec<String>,
    pub versions: Vec<String>,
    pub liveries: Vec<String>,
    shadow: Option<Shadow>,
    numbers: Places,
}

impl Actor {
    fn parse(data: &[u8], path: &str) -> Result<Self, ModelError> {
        let car = Message::new(data)?.message(CAR)?;
        let meshes = car.message(12)?;
        let attachment = |field: u32, bone: &str| -> Result<Option<Attachment>, Malformed> {
            let mesh = meshes.message(field)?;
            let bone = Some(mesh.text(2)).filter(|bone| !bone.is_empty()).unwrap_or(bone).to_owned();
            let transform = placement(&mesh.message(3)?)?;
            let mesh = mesh.text(1).to_owned();
            Ok((!mesh.is_empty()).then_some(Attachment { mesh, bone, transform }))
        };
        let mut fixed = Vec::new();
        for (field, _) in FIXED {
            // Without a bone of its own a mesh is in car space.
            fixed.extend(attachment(field, "")?.map(|attachment| (field, attachment)));
        }
        let (mut tyres, mut rims) = ([const { None }; 4], [const { None }; 4]);
        for (at, wheel) in WHEELS.iter().enumerate() {
            tyres[at] = attachment(wheel.tyre, wheel.tyre_bone)?;
            rims[at] = attachment(wheel.rim, wheel.rim_bone)?;
        }
        let customization = car.message(13)?;
        let decal = car.message(28)?;
        let shadow = (!decal.text(4).is_empty()).then(|| Shadow {
            texture: decal.text(4).to_owned(),
            center: [decal.float(8), decal.float(5)],
            size: [decal.float(1), decal.float(2)],
        });
        let folder = path.rsplit_once(['\\', '/']).map_or("", |(folder, _)| folder);
        Ok(Self {
            folder: folder.to_owned(),
            id: stem(path).to_owned(),
            body: meshes.text(BODY).to_owned(),
            fixed,
            tyres,
            rims,
            tyre_textures: car.text(18).to_owned(),
            rim_options: unique(customization.texts(7).chain(customization.texts(20))),
            versions: unique(customization.texts(10)),
            liveries: unique(customization.texts(11)),
            shadow,
            numbers: Places::parse(&car)?,
        })
    }
}

/// The files of a car, read on demand.
pub struct Garage<'a> {
    pub library: &'a Library<'a>,
    pub materials: Materials<'a>,
    pub designs: HashMap<String, Rc<Design>>,
    pub paints: HashMap<String, Values>,
}

impl Garage<'_> {
    /// Reads and parses a file; a failure is noted and gives `None`.
    pub fn load<T, E: Into<ModelError>>(
        &mut self,
        path: &str,
        parse: impl FnOnce(&[u8]) -> Result<T, E>,
    ) -> Option<T> {
        let result = self.library.read(path).and_then(|data| parse(&data).map_err(Into::into));
        result.map_err(|error| self.materials.problem(path, &error)).ok()
    }

    /// One text field of a file; `None` without a path.
    pub fn load_text(&mut self, path: &str, field: u32) -> Option<String> {
        if path.is_empty() {
            return None;
        }
        self.load(path, |data| Ok::<_, Malformed>(Message::new(data)?.text(field).to_owned()))
    }

    /// Reads the rims behind a `.compatiblerim`.
    fn rim(&mut self, path: &str) -> Option<RimSet> {
        let (rims, offsets, tyres) = self.load(path, |data| {
            let file = Message::new(data)?;
            let tyre = |field| file.texts(field).next().unwrap_or("").to_owned();
            let rims = [file.text(1).to_owned(), file.text(4).to_owned()];
            Ok::<_, Malformed>((rims, [file.float(2), file.float(5)], [tyre(3), tyre(6)]))
        })?;
        let mut set = RimSet { offsets, ..RimSet::default() };
        for (axle, path) in rims.iter().enumerate() {
            let axle_rims = self.load(path, |data| {
                let file = Message::new(data)?;
                let designs: Vec<String> = file.texts(10).map(str::to_owned).collect();
                Ok::<_, Malformed>((
                    [file.text(5).to_owned(), file.text(6).to_owned()],
                    designs,
                    file.text(11).to_owned(),
                ))
            })?;
            let (sides, designs, name) = axle_rims;
            for (side, mesh) in sides.into_iter().enumerate() {
                set.rims[axle * 2 + side] = mesh;
            }
            if set.design.is_empty() {
                set.design = designs.first().cloned().unwrap_or_default();
            }
            set.designs.extend(designs.iter().map(|design| key(design)));
            if set.name.is_empty() {
                set.name = name;
            }
        }
        for (axle, path) in tyres.iter().enumerate() {
            set.tyres[axle] = self.load_text(path, 7).unwrap_or_default();
        }
        Some(set)
    }

    /// The mesh behind a `.compatiblepart`; `None` for parts without one, like engines.
    fn part(&mut self, path: &str) -> Option<ExtraPart> {
        let (part, replaces, bone, transform) = self.load(path, |data| {
            let file = Message::new(data)?;
            let transform = placement(&file.message(5)?)?;
            Ok::<_, Malformed>((
                file.text(1).to_owned(),
                file.number(2) == 0,
                file.text(3).to_owned(),
                transform,
            ))
        })?;
        let (mesh, design) = self.load(&part, |data| {
            let file = Message::new(data)?;
            Ok::<_, Malformed>((file.text(5).to_owned(), file.texts(7).next().unwrap_or("").to_owned()))
        })?;
        let attachment = Attachment { mesh, bone, transform };
        (!attachment.mesh.is_empty()).then_some(ExtraPart { attachment, replaces, design })
    }
}

/// Meshes of one choice of rims.
#[derive(Default)]
struct RimSet {
    name: String,
    /// Front left, front right, rear left, rear right.
    rims: [String; 4],
    /// Front and rear.
    tyres: [String; 2],
    /// Metres outwards.
    offsets: [f32; 2],
    /// The design for a livery that has none for these rims.
    design: String,
    /// Keys of all designs.
    designs: HashSet<String>,
}

struct ExtraPart {
    attachment: Attachment,
    /// Takes the place of everything on its bone, instead of adding to it.
    replaces: bool,
    design: String,
}

/// The bones of a car, across the meshes that make it up.
#[derive(Default)]
struct Skeleton {
    /// Parent and placement relative to it.
    bones: HashMap<String, (String, Matrix)>,
}

impl Skeleton {
    fn add(&mut self, mesh: &Mesh, attachment: Option<&Attachment>) {
        let bones = &mesh.lods[0].bones;
        let names: HashSet<&str> = bones.iter().map(|bone| bone.name.as_str()).collect();
        for bone in bones {
            let root = !names.contains(bone.parent.as_str());
            let placed = match attachment {
                Some(attachment) if root => {
                    (attachment.bone.clone(), compose(&attachment.transform, &bone.matrix))
                }
                _ => (bone.parent.clone(), bone.matrix),
            };
            self.bones.entry(bone.name.clone()).or_insert(placed);
        }
    }

    /// The bone and everything above it. The limit is for damaged skeletons that loop.
    fn ancestry<'a>(&'a self, bone: &'a str) -> impl Iterator<Item = &'a (String, Matrix)> {
        let next = |bone: &&'a (String, Matrix)| self.bones.get(&bone.0);
        std::iter::successors(self.bones.get(bone), next).take(MAX_DEPTH)
    }

    fn world(&self, bone: &str) -> Option<Matrix> {
        self.ancestry(bone).map(|bone| bone.1).reduce(|inner, outer| compose(&outer, &inner))
    }

    /// Whether it is one of the bones in `tops` or below one.
    fn is_within(&self, bone: &str, tops: &HashSet<&str>) -> bool {
        tops.contains(bone) || self.ancestry(bone).any(|above| tops.contains(above.0.as_str()))
    }
}

/// Meshes and where they are, without duplicates.
#[derive(Default)]
struct Parts {
    parts: Vec<Part>,
    known: HashMap<(String, [u32; 16]), usize>,
}

impl Parts {
    fn add(&mut self, path: &str, mesh: &Mesh, matrix: Matrix) -> usize {
        *self.known.entry((key(path), matrix.map(f32::to_bits))).or_insert_with(|| {
            self.parts.push(Part { mesh: path.to_owned(), matrix, lods: mesh.summary() });
            self.parts.len() - 1
        })
    }
}

/// Assembles the car of an `.actor`. `selected` is the preset or final state to start with.
pub fn scene(files: &dyn Files, path: &str, selected: Option<&str>) -> Result<Scene, ModelError> {
    let library = Library::new(files);
    let data = library.read(path)?;
    let actor = Actor::parse(&data, path)?;
    if actor.body.is_empty() {
        return Err(ModelError::Unsupported("this car has no body"));
    }
    let materials = Materials::new(&library);
    let mut garage = Garage { library: &library, materials, designs: HashMap::new(), paints: HashMap::new() };
    let (presets, livery) = presets(&mut garage, &actor, selected)?;

    let rims = actor.rim_options.iter().chain(presets.iter().map(|preset| &preset.rim));
    let rims = unique(rims.map(String::as_str)).into_iter();
    let mut rims: Vec<(String, RimSet)> =
        rims.filter_map(|path| Some((key(&path), garage.rim(&path)?))).collect();
    if rims.is_empty() {
        let mesh = |attachment: &Option<Attachment>| {
            attachment.as_ref().map(|attachment| attachment.mesh.clone()).unwrap_or_default()
        };
        let rim = RimSet {
            rims: std::array::from_fn(|at| mesh(&actor.rims[at])),
            tyres: [mesh(&actor.tyres[0]), mesh(&actor.tyres[2])],
            ..RimSet::default()
        };
        rims.push((String::new(), rim));
    }
    let mut extras: HashMap<String, Option<ExtraPart>> = HashMap::new();
    for (path, _) in presets.iter().flat_map(|preset| &preset.parts) {
        extras.entry(key(path)).or_insert_with(|| garage.part(path));
    }

    let meshes = load_meshes(&mut garage, &actor, &rims, &extras);
    let mesh = |path: &str| meshes.get(&key(path));
    let body = mesh(&actor.body).ok_or_else(|| ModelError::Missing(actor.body.clone()))?;
    let mut skeleton = Skeleton::default();
    skeleton.add(body, None);
    for (_, attachment) in &actor.fixed {
        if let Some(mesh) = mesh(&attachment.mesh) {
            skeleton.add(mesh, Some(attachment));
        }
    }

    let names = Names::load(files);
    let mut parts = Parts::default();
    let mut liveries = Vec::new();
    for preset in &presets {
        let tyres = garage.tyres(preset, &actor.tyre_textures);
        let mut assembly = Assembly {
            garage: &mut garage,
            actor: &actor,
            preset,
            skeleton: &skeleton,
            meshes: &meshes,
            parts: &mut parts,
            tyres,
        };
        let shown = assembly.car(body, &extras)?;
        let wheels = rims.iter().map(|(_, rim)| assembly.wheels(rim)).collect::<Result<_, _>>()?;
        let version =
            garage.load_text(&preset.version, 2).map(|name| names.find(&actor.id, &name)).unwrap_or_default();
        let name =
            garage.load_text(&preset.path, 2).map(|name| names.find(&actor.id, &name)).unwrap_or_default();
        let numbers = actor.numbers.numbers(&preset.number, |bone| skeleton.world(bone));
        library.spend(name.len() + version.len() + numbers.iter().map(Number::size).sum::<usize>())?;
        let rim = key(&preset.rim);
        let thumbnail = format!(
            r"{}\generated\thumbnails\{}-{}-{}.texture",
            actor.folder,
            actor.id,
            stem(&preset.version),
            stem(&preset.path)
        );
        let picture = files.read(&thumbnail);
        library.spend(picture.as_ref().map_or(0, Vec::len))?;
        liveries.push(Livery {
            path: preset.path.clone(),
            name,
            version,
            thumbnail: picture.map(|_| thumbnail),
            rim: rims.iter().position(|known| known.0 == rim).unwrap_or(0),
            parts: shown,
            wheels,
            numbers,
        });
    }
    let rims = rims.into_iter().map(|(_, rim)| Rim { name: names.find(&actor.id, &rim.name) });
    let (materials, problems) = garage.materials.finish();
    Ok(Scene {
        parts: parts.parts,
        materials,
        rims: rims.collect(),
        liveries,
        livery,
        shadow: actor.shadow,
        problems,
    })
}

/// Reads the structure of every mesh the scene may need, by path.
fn load_meshes(
    garage: &mut Garage,
    actor: &Actor,
    rims: &[(String, RimSet)],
    extras: &HashMap<String, Option<ExtraPart>>,
) -> HashMap<String, Mesh> {
    let fixed = actor.fixed.iter().map(|(_, attachment)| &attachment.mesh);
    let extras = extras.values().flatten().map(|part| &part.attachment.mesh);
    let wheels = rims.iter().flat_map(|(_, rim)| rim.rims.iter().chain(&rim.tyres));
    let paths = std::iter::once(&actor.body).chain(fixed).chain(extras).chain(wheels);
    let paths = unique(paths.map(String::as_str));
    let mut meshes = HashMap::new();
    for (path, mesh) in paths.iter().zip(outlines(garage.library.files, &paths)) {
        match mesh {
            Ok(mesh) => _ = meshes.insert(key(path), mesh),
            Err(error) => garage.materials.problem(path, &error),
        }
    }
    meshes
}

/// Puts the parts of one livery in place.
struct Assembly<'a, 'b> {
    garage: &'a mut Garage<'b>,
    actor: &'a Actor,
    preset: &'a Preset,
    skeleton: &'a Skeleton,
    meshes: &'a HashMap<String, Mesh>,
    parts: &'a mut Parts,
    /// Changes to the material of the tyres.
    tyres: Changes,
}

impl Assembly<'_, '_> {
    /// Everything but the wheels.
    fn car(
        &mut self,
        body: &Mesh,
        extras: &HashMap<String, Option<ExtraPart>>,
    ) -> Result<Vec<Shown>, ModelError> {
        let extras: Vec<_> = self
            .preset
            .parts
            .iter()
            .filter_map(|(path, design)| Some((extras.get(&key(path))?.as_ref()?, design)))
            .collect();
        let replaced: HashSet<&str> = extras
            .iter()
            .filter(|(part, _)| part.replaces)
            .map(|(part, _)| part.attachment.bone.as_str())
            .collect();
        let bones = self.skeleton.bones.keys().map(|bone| library::ENTRY + bone.len());
        self.garage.library.spend(bones.sum())?;
        let is_replaced = |bone: &str| self.skeleton.is_within(bone, &replaced);
        let mut hide: Vec<String> =
            self.skeleton.bones.keys().filter(|bone| is_replaced(bone)).cloned().collect();
        hide.sort_unstable();
        let fixed: Vec<&Attachment> = self
            .actor
            .fixed
            .iter()
            .filter(|(field, attachment)| {
                let implied = FIXED.iter().find(|fixed| fixed.0 == *field).map_or("", |fixed| fixed.1);
                let bone = if attachment.bone.is_empty() { implied } else { &attachment.bone };
                bone.is_empty() || !is_replaced(bone)
            })
            .map(|(_, attachment)| attachment)
            .collect();

        let design = self.garage.design(&self.preset.design);
        let sections = self.garage.sections(self.preset, &[&design])?;
        let part = self.parts.add(&self.actor.body, body, super::IDENTITY);
        let materials = self.materials(body, &sections)?;
        let mut shown = vec![Shown { part, hide: hide.clone(), materials }];
        for attachment in fixed {
            shown.extend(self.attach(attachment, &attachment.transform, &sections, &hide)?);
        }
        for (part, chosen) in extras {
            let own = self.garage.design(if chosen.is_empty() { &part.design } else { chosen });
            let sections = self.garage.sections(self.preset, &[&design, &own])?;
            let attachment = &part.attachment;
            shown.extend(self.attach(attachment, &attachment.transform, &sections, &[])?);
        }
        Ok(shown)
    }

    /// Four rims and four tyres.
    fn wheels(&mut self, rim: &RimSet) -> Result<Vec<Shown>, ModelError> {
        self.garage.library.spend(self.preset.rim_designs.len() * library::ENTRY)?;
        let offered = |design: &&String| rim.designs.contains(&key(design));
        let design = self.preset.rim_designs.iter().find(offered).unwrap_or(&rim.design);
        let design = self.garage.design(design);
        let sections = self.garage.sections(self.preset, &[&design])?;
        let mut shown = Vec::new();
        for (at, wheel) in WHEELS.iter().enumerate() {
            let axle = at / 2;
            let offset = if wheel.left { rim.offsets[axle] } else { -rim.offsets[axle] };
            let base = |attachment: &Option<Attachment>, bone: &str| {
                attachment.as_ref().map_or((bone.to_owned(), super::IDENTITY), |attachment| {
                    (attachment.bone.clone(), attachment.transform)
                })
            };
            let (bone, transform) = base(&self.actor.rims[at], wheel.rim_bone);
            let attachment = Attachment { mesh: rim.rims[at].clone(), bone, transform };
            let placement = compose(&attachment.transform, &shifted(offset));
            shown.extend(self.attach(&attachment, &placement, &sections, &[])?);

            let (bone, transform) = base(&self.actor.tyres[at], wheel.tyre_bone);
            let attachment = Attachment { mesh: rim.tyres[axle].clone(), bone, transform };
            let placement = compose(&attachment.transform, &shifted(offset));
            let placement = if wheel.left { placement } else { compose(&placement, &TURNED) };
            shown.extend(self.attach(&attachment, &placement, &Sections::new(), &[])?);
        }
        Ok(shown)
    }

    fn attach(
        &mut self,
        attachment: &Attachment,
        transform: &Matrix,
        sections: &Sections,
        hide: &[String],
    ) -> Result<Option<Shown>, ModelError> {
        let names: usize = hide.iter().map(|bone| library::ENTRY + bone.len()).sum();
        self.garage.library.spend(library::ENTRY + names)?;
        let Some(mesh) = self.meshes.get(&key(&attachment.mesh)) else { return Ok(None) };
        let matrix = if attachment.bone.is_empty() {
            *transform
        } else if let Some(bone) = self.skeleton.world(&attachment.bone) {
            compose(&bone, transform)
        } else {
            let error = ModelError::Unsupported("the car has no bone for this part");
            self.garage.materials.problem(&attachment.mesh, &error);
            return Ok(None);
        };
        let materials = self.materials(mesh, sections)?;
        let part = self.parts.add(&attachment.mesh, mesh, matrix);
        Ok(Some(Shown { part, hide: hide.to_vec(), materials }))
    }

    /// Materials for every section of a mesh.
    fn materials(&mut self, mesh: &Mesh, sections: &Sections) -> Result<Vec<Vec<usize>>, ModelError> {
        self.garage.library.spend(mesh.sections() * library::ENTRY)?;
        let lods = mesh.lods.iter().map(|lod| {
            let batches =
                lod.batches.iter().map(|batch| match sections.get(&batch.name.to_ascii_uppercase()) {
                    Some((material, changes)) => {
                        let material = if material.is_empty() { &batch.material } else { material };
                        self.garage.materials.changed(material, changes)
                    }
                    None if self.garage.materials.source(&batch.material).is_tyre() => {
                        self.garage.materials.changed(&batch.material, &self.tyres)
                    }
                    None => self.garage.materials.plain(&batch.material),
                });
            batches.collect()
        });
        lods.collect()
    }
}

/// English names from the game's interface.
struct Names {
    names: HashMap<String, String>,
}

impl Names {
    fn load(files: &dyn Files) -> Self {
        let data = files.read(r"uiresources\localization\en.cars.loc").unwrap_or_default();
        let text = String::from_utf8_lossy(&data);
        let entries = text.lines().filter_map(|line| line.split_once('='));
        Self { names: entries.map(|(key, name)| (slug(key), name.trim().to_owned())).collect() }
    }

    /// The name for something with this description, which is also the name if there is no better one.
    fn find(&self, car: &str, description: &str) -> String {
        let own = self.names.get(&slug(&format!("{car}_{description}")));
        let name = own.or_else(|| self.names.get(&slug(description)));
        name.map_or(description, String::as_str).to_owned()
    }
}

/// Lower case, with one `_` for every run of other characters.
fn slug(text: &str) -> String {
    let words = text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty());
    words.map(str::to_ascii_lowercase).collect::<Vec<_>>().join("_")
}
