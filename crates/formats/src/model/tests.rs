use std::collections::HashMap;

use super::*;

/// Writes protobuf messages.
#[derive(Default, Clone)]
struct Writer(Vec<u8>);

fn message() -> Writer {
    Writer::default()
}

impl Writer {
    fn varint(mut self, mut value: u64) -> Self {
        while value >= 0x80 {
            self.0.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.0.push(value as u8);
        self
    }

    fn number(self, field: u64, value: u64) -> Self {
        self.varint(field << 3).varint(value)
    }

    fn float(self, field: u64, value: f32) -> Self {
        let mut writer = self.varint(field << 3 | 5);
        writer.0.extend(value.to_le_bytes());
        writer
    }

    fn bytes(self, field: u64, bytes: &[u8]) -> Self {
        let mut writer = self.varint(field << 3 | 2).varint(bytes.len() as u64);
        writer.0.extend(bytes);
        writer
    }

    fn text(self, field: u64, text: &str) -> Self {
        self.bytes(field, text.as_bytes())
    }

    fn message(self, field: u64, message: Writer) -> Self {
        self.bytes(field, &message.0)
    }

    fn floats(self, field: u64, floats: &[f32]) -> Self {
        let bytes: Vec<u8> = floats.iter().flat_map(|float| float.to_le_bytes()).collect();
        self.bytes(field, &bytes)
    }

    fn varints(self, field: u64, values: impl IntoIterator<Item = u64>) -> Self {
        let packed = values.into_iter().fold(message(), Self::varint);
        self.message(field, packed)
    }
}

fn vector(values: &[f32]) -> Writer {
    values.iter().zip(1..).fold(message(), |writer, (&value, field)| writer.float(field, value))
}

#[derive(Default)]
struct Memory(HashMap<String, Vec<u8>>);

impl Memory {
    fn with(mut self, path: &str, file: Writer) -> Self {
        self.0.insert(key(path), file.0);
        self
    }
}

impl Files for Memory {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.0.get(&key(path)).cloned()
    }
}

fn batch(name: &str, start: u64, count: u64, material: &str) -> Writer {
    message().text(1, name).number(2, start).number(3, count).text(4, material)
}

fn bone(name: &str, parent: &str, position: [f32; 3]) -> Writer {
    let [x, y, z] = position;
    let matrix = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0];
    message().text(1, name).text(2, parent).message(3, vector(&matrix))
}

/// One triangle.
fn triangle(section: &str, material: &str) -> Writer {
    message()
        .message(4, batch(section, 0, 3, material))
        .floats(5, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0])
        .varints(11, [0, 1, 2])
}

fn floats(payload: &[u8], at: usize, count: usize) -> Vec<f32> {
    let bytes = payload[at..at + count * 4].chunks_exact(4);
    bytes.map(|bytes| f32::from_le_bytes(bytes.try_into().unwrap())).collect()
}

#[test]
fn lays_out_the_payload_as_the_header_says() {
    // More than 128 vertices, so that some indices take two bytes in the file.
    const VERTICES: usize = 200;
    let positions: Vec<f32> = (0..VERTICES * 3).map(|at| at as f32 - 100.0).collect();
    let uv: Vec<f32> = (0..VERTICES * 2).map(|at| at as f32 / 8.0).collect();
    // The last vertex leans on the second bone, the others on the first.
    let mut weights = [1.0, 0.0, 0.0, 0.0].repeat(VERTICES);
    weights[VERTICES * 4 - 4..].copy_from_slice(&[0.25, 0.75, 0.0, 0.0]);
    let lod = message()
        .message(4, batch("GLASS", 0, 3, "a.material"))
        .message(4, batch("PAINT", 3, 3, "b.material"))
        .floats(5, &positions)
        .floats(7, &uv)
        .floats(8, &vec![0.0; VERTICES * 4])
        .floats(9, &weights)
        .floats(10, &[0.0, 1.0, 0.0, 0.0].repeat(VERTICES))
        .varints(11, [0, 1, 2, 3, 130, 199])
        .message(12, bone("ROOT", "", [0.0; 3]))
        .message(12, bone("DOOR", "ROOT", [0.0; 3]));
    let far = triangle("PAINT", "b.material").float(3, 20.0);
    let files = Memory::default().with(r"x\body.mesh", message().message(5, lod).message(5, far));

    let (header, payload) = geometry(&files, "x/Body.mesh", 0).unwrap();
    assert_eq!(header.vertices, VERTICES);
    assert_eq!(floats(&payload, header.position, VERTICES * 3), positions);
    assert_eq!(floats(&payload, header.uv[0].unwrap(), VERTICES * 2), uv);
    assert_eq!((header.normal, header.tangent, header.uv[1]), (None, None, None), "absent or all zero");
    let indices = payload[header.index..][..header.indices * 4].chunks_exact(4);
    let indices: Vec<u32> = indices.map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap())).collect();
    assert_eq!(indices, [0, 1, 2, 3, 130, 199]);
    let sections: Vec<_> =
        header.sections.iter().map(|section| (section.name.as_str(), section.start, section.count)).collect();
    assert_eq!(sections, [("GLASS", 0, 3), ("PAINT", 3, 3)]);
    assert_eq!((header.min, header.max), ([-100.0, -99.0, -98.0], [497.0, 498.0, 499.0]));
    let bones = &payload[header.bone.unwrap()..];
    assert_eq!(bones.len(), VERTICES * 2);
    assert_eq!((&bones[..2], &bones[VERTICES * 2 - 2..]), (&[0, 0][..], &[1, 0][..]));
    for offset in [header.position, header.uv[0].unwrap(), header.index, header.bone.unwrap()] {
        assert_eq!(offset % 4, 0);
    }

    let (far, _) = geometry(&files, r"x\body.mesh", 1).unwrap();
    assert_eq!((far.vertices, far.bone), (3, None));
    let lods = scene(&files, r"x\body.mesh").unwrap().parts.remove(0).lods;
    assert_eq!((lods[0].triangles, lods[1].distance), (2, 20.0));
}

#[test]
fn refuses_damaged_meshes() {
    let load = |file: Writer| {
        let files = Memory::default().with("a.mesh", file);
        let scene = scene(&files, "a.mesh").map(|_| ());
        (scene, geometry(&files, "a.mesh", 0).map(|_| ()))
    };
    let mesh = |lod: Writer| message().message(5, lod);
    let points = [0.0; 9];

    assert!(load(message()).0.is_err());
    assert!(matches!(load(mesh(triangle("A", ""))), (Ok(()), Ok(()))));
    let cut = {
        let mut file = mesh(triangle("A", ""));
        file.0.truncate(file.0.len() - 3);
        file
    };
    assert!(matches!(load(cut), (Err(ModelError::Malformed(_)), Err(ModelError::Malformed(_)))));

    let outside = message().floats(5, &points).varints(11, [0, 1, 3]);
    assert!(matches!(load(mesh(outside)).1, Err(ModelError::Index { index: 3, vertices: 3 })));
    let short = message().floats(5, &points).floats(6, &points[..6]).varints(11, [0, 1, 2]);
    assert!(matches!(load(mesh(short)).1, Err(ModelError::Stream { stream: "normals", .. })));
    for (start, count) in [(0, 6), (1, 3), (u64::MAX, 3), (0, 2)] {
        let section =
            message().message(4, batch("A", start, count, "")).floats(5, &points).varints(11, [0, 1, 2]);
        assert!(matches!(load(mesh(section)).1, Err(ModelError::Section(_))), "{start} {count}");
    }
    let unskinned =
        triangle("A", "").message(12, bone("A", "", [0.0; 3])).message(12, bone("B", "A", [0.0; 3]));
    assert!(matches!(load(mesh(unskinned)).1, Err(ModelError::Stream { stream: "bone weights", .. })));

    let files = Memory::default().with("a.mesh", mesh(triangle("A", "")));
    assert!(matches!(geometry(&files, "a.mesh", 1), Err(ModelError::Lod(1))));
    assert!(matches!(geometry(&files, "b.mesh", 0), Err(ModelError::Missing(_))));
    assert!(matches!(scene(&files, "a.texture"), Err(ModelError::Unsupported(_))));
}

/// A material file with scalar and colour variables and textures.
fn material(shader: &str, scalars: &[(&str, f32)], textures: &[(&str, &str)]) -> Writer {
    let mut file = message().text(1, shader);
    for (name, value) in scalars {
        file = file.message(4, message().text(1, name).message(2, vector(&[*value])));
    }
    for (slot, path) in textures {
        file = file.message(5, message().text(1, slot).message(2, message().text(2, path)));
    }
    file
}

fn color(name: &str, color: [f32; 4]) -> Writer {
    message().text(1, name).message(2, message().message(4, vector(&color)))
}

fn overriding(file: Writer, field: u64, name: &str, own: bool) -> Writer {
    file.message(field, message().text(1, name).number(2, own.into()))
}

/// The only material of a mesh that uses `path`.
fn look(files: Memory, path: &str) -> (Material, Vec<String>) {
    let files = files.with("a.mesh", message().message(5, triangle("A", path)));
    let mut scene = scene(&files, "a.mesh").unwrap();
    assert_eq!(scene.materials.len(), 1);
    (scene.materials.remove(0), scene.problems)
}

#[test]
fn takes_from_the_parent_what_a_material_does_not_override() {
    let grandparent = material(
        "UberVehicleMaterial",
        &[("Base_Roughness", 0.1), ("Base_Metalness", 0.2), ("Base_ClearCoat", 0.3)],
        &[],
    );
    let parent = material(
        "UberVehicleMaterial",
        &[
            ("Base_Roughness", 0.4),
            ("Base_HasBaseColorMap", 1.0),
            ("Base_HasNormalMap", 1.0),
            ("Base_NormalScale", 1.0),
        ],
        &[("Base_BaseColorMap", "parent.texture"), ("Base_NormalMap", "bumps.texture")],
    )
    .text(20, "grandparent.material");
    let child = material(
        "UberVehicleMaterial",
        &[
            ("Base_Roughness", 0.9),
            ("Base_Metalness", 0.8),
            ("Base_ClearCoat", 0.7),
            ("Base_AmbientOcclusion", 0.6),
        ],
        &[("Base_BaseColorMap", "child.texture"), ("Base_NormalMap", "stale.texture")],
    )
    .text(20, "parent.material");
    let child = overriding(overriding(child, 21, "Base_Metalness", true), 21, "Base_ClearCoat", false);
    let child = overriding(child, 22, "Base_BaseColorMap", true);
    // The parent keeps nothing of its own but its textures and the switches the grandparent lacks.
    let parent = overriding(parent, 21, "Base_Roughness", true);

    let files = Memory::default()
        .with("grandparent.material", grandparent)
        .with("parent.material", parent)
        .with("child.material", child);
    let (material, problems) = look(files, "Child.material");
    assert_eq!(problems, [""; 0]);
    let base = material.base;
    assert_eq!(base.metalness.offset, 0.8, "overridden");
    assert_eq!(base.roughness.offset, 0.4, "from the parent");
    assert_eq!(base.clearcoat.offset, 0.3, "from the grandparent, listed but not overridden");
    assert_eq!(base.occlusion.offset, 0.6, "unknown to the ancestors");
    assert_eq!(base.color.map.unwrap().texture, "child.texture");
    assert_eq!(base.normal.unwrap().map.texture, "bumps.texture");
}

#[test]
fn survives_materials_that_are_missing_or_their_own_parent() {
    let own = material("DefaultMaterial", &[("Roughness", 0.7)], &[]).text(20, "Loop.material");
    let (material, problems) = look(Memory::default().with("loop.material", own), "loop.material");
    assert_eq!((material.base.roughness.offset, problems.len()), (0.7, 0));
    let (_, problems) = look(Memory::default(), "gone.material");
    assert_eq!(problems, ["no such file: gone.material"]);
}

#[test]
fn works_covering_layers_into_the_base() {
    let file = |splat: &[(&str, f32)]| {
        let mut scalars = vec![
            ("Base_Roughness", 0.9),
            ("Base_Metalness", 0.5),
            ("Red_Enable", 1.0),
            ("Red_Roughness", 0.2),
            ("Red_Metalness", 0.1),
            ("RedOverrideReplace_BaseColor", 1.0),
            ("RedOverrideReplace_Roughness", 1.0),
            ("RedOverrideMultiply_Metalness", 1.0),
            ("Green_Enable", 1.0),
            ("GreenOverrideReplace_BaseColor", 1.0),
        ];
        scalars.extend(splat);
        material("UberVehicleMaterial", &scalars, &[("SpatMap", "splat.texture")])
            .message(4, color("Base_Basecolor", [1.0, 1.0, 1.0, 1.0]))
            .message(4, color("Red_Basecolor", [0.5, 0.25, 0.0, 1.0]))
            .message(4, color("Splatmap_Constant", [1.0, 0.0, 0.0, 0.0]))
    };
    let constant = file(&[("Splatmap_UseConstant", 1.0)]);
    let (material, _) = look(Memory::default().with("a.material", constant), "a.material");
    assert_eq!(material.base.color.factor, [0.5, 0.25, 0.0, 1.0]);
    assert_eq!((material.base.roughness.offset, material.base.metalness.offset), (0.2, 0.5));
    let [red] = &material.layers[..] else { panic!("green has no weight") };
    assert!(red.color.is_none() && red.roughness.is_none());
    assert_eq!(red.metalness.as_ref().unwrap().op, Op::Multiply);
    assert_eq!(material.splat.unwrap().constant, [1.0, 0.0, 0.0]);

    let (material, _) = look(Memory::default().with("a.material", file(&[])), "a.material");
    assert_eq!(material.base.roughness.offset, 0.9);
    assert_eq!(material.layers.iter().map(|layer| layer.channel).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(material.splat.unwrap().map.unwrap().texture, "splat.texture");
}

const BLUE: &str = r"content\cars\test\presets\blue.visualcarpreset";

/// A version of the car that swaps the spoiler.
fn version<'a>(liveries: impl IntoIterator<Item = &'a str>) -> Writer {
    let version = message().text(2, "Standard").text(5, "rim.compatiblerim").text(9, "wing.compatiblepart");
    liveries.into_iter().fold(version, |version, livery| version.text(8, livery))
}

/// A car with a body, one rim option, and a livery that paints the body.
fn car<'a>(versions: impl IntoIterator<Item = &'a str>) -> Memory {
    const CAR: &str = r"content\cars\test";
    let mesh = |lod: Writer| message().message(5, lod);
    let attached = |mesh: &str, bone: &str| message().text(1, mesh).text(2, bone);
    let skeleton = [
        bone("CAR_BODY", "", [0.0, 0.0, 0.0]),
        bone("HUB_LF", "CAR_BODY", [0.8, 0.3, 1.0]),
        bone("WHEEL_LF", "HUB_LF", [0.0, 0.0, 0.1]),
        bone("TYRE_RF", "CAR_BODY", [-0.8, 0.3, 1.1]),
        bone("WING", "CAR_BODY", [0.0, 1.0, -2.0]),
        bone("WING_FLAP", "WING", [0.0, 0.1, 0.0]),
    ];
    let body =
        skeleton.into_iter().fold(triangle("EXT_SKIN", "paint.material"), |lod, bone| lod.message(12, bone));
    let meshes = message()
        .text(1, "body.mesh")
        .message(3, attached("tyre.mesh", "TYRE_RF"))
        .message(6, attached("rim.mesh", "WHEEL_LF"));
    let customization = message().text(7, "rim.compatiblerim");
    let customization = versions.into_iter().fold(customization, |list, version| list.text(10, version));
    let actor = message().message(103, message().message(12, meshes).message(13, customization));

    let paint = material(
        "UberVehicleMaterial",
        &[
            ("Red_Enable", 1.0),
            ("Red_Metalness", 0.9),
            ("RedOverrideReplace_BaseColor", 1.0),
            ("RedOverrideReplace_Metalness", 1.0),
        ],
        &[("SpatMap", "splat.texture")],
    );
    let slot = message()
        .text(1, "EXT_SKIN")
        .text(2, "SKIN")
        .text(3, "paint.material")
        .message(6, message().message(1, message().number(1, 1)));
    let state = message().text(1, "paint.material").message(2, message().text(10, "blue.oemmultilayercolor"));
    Memory::default()
        .with(&format!(r"{CAR}\test.actor"), actor)
        .with("body.mesh", mesh(body))
        .with("tyre.mesh", mesh(triangle("EXT_TYRE", "paint.material")))
        .with("rim.mesh", mesh(triangle("EXT_RIM", "paint.material")))
        .with("wing.mesh", mesh(triangle("EXT_SKIN", "paint.material")))
        .with(
            "rim.compatiblerim",
            message().text(1, "r.rimmesh").float(2, 0.02).text(3, "t.tyremesh").text(4, "r.rimmesh"),
        )
        .with("r.rimmesh", message().text(5, "rim.mesh").text(6, "gone.mesh").text(11, "Alloy"))
        .with("t.tyremesh", message().text(7, "tyre.mesh"))
        .with("standard.mechanicalcarpreset", version([BLUE]))
        .with(BLUE, message().text(2, "Blue One").text(5, "a.cardesign").message(8, state))
        .with("a.cardesign", message().text(1, "a.design"))
        .with("a.design", message().message(3, slot))
        .with("blue.oemmultilayercolor", message().message(3, vector(&[0.0, 0.1, 0.8])).number(9, 1))
        .with("wing.compatiblepart", message().text(1, "wing.carpart").text(3, "WING"))
        .with("wing.carpart", message().text(5, "wing.mesh"))
        .with("paint.material", paint)
}

#[test]
fn assembles_a_car_in_its_livery() {
    let scene = scene(&car(["standard.mechanicalcarpreset"]), BLUE).unwrap();
    let livery = &scene.liveries[scene.livery];
    assert_eq!((livery.name.as_str(), livery.version.as_str(), livery.rim), ("Blue One", "Standard", 0));
    assert_eq!(scene.rims[0].name, "Alloy");
    let mesh = |shown: &Shown| (scene.parts[shown.part].mesh.clone(), scene.parts[shown.part].matrix);

    // The factory colour changes the paint and leaves the metal as it is.
    let paint = &scene.materials[livery.parts[0].materials[0][0]];
    let layer = &paint.layers[0];
    assert_eq!(layer.color.as_ref().unwrap().value.factor[..3], [0.0, 0.1, 0.8]);
    assert_eq!(layer.metalness.as_ref().unwrap().value.offset, 0.9);

    // The new wing sits on the bone of the old one, which goes with everything on it.
    assert_eq!(livery.parts[0].hide, ["WING", "WING_FLAP"]);
    let (wing, matrix) = mesh(&livery.parts[1]);
    assert_eq!((wing.as_str(), &matrix[12..15]), ("wing.mesh", &[0.0, 1.0, -2.0][..]));
    assert!(livery.parts[1].hide.is_empty());

    let wheels: Vec<_> = livery.wheels[0].iter().map(mesh).collect();
    let rim = wheels.iter().find(|wheel| wheel.0 == "rim.mesh").unwrap();
    assert_eq!(rim.1[12..15], [0.82, 0.3, 1.1], "at its bone, moved outwards by the offset");
    let tyre = wheels.iter().find(|wheel| wheel.0 == "tyre.mesh").unwrap();
    assert_eq!((tyre.1[0], tyre.1[10], tyre.1[12]), (-1.0, -1.0, -0.82), "turned around on the right");

    // The right rim does not exist; everything else is still there.
    assert!(scene.problems.contains(&"no such file: gone.mesh".to_owned()), "{:?}", scene.problems);
}

const TEST_CAR: &str = r"content\cars\test\test.actor";

#[test]
fn shows_a_livery_once_however_often_files_name_it() {
    let versions = ["standard.mechanicalcarpreset", "Standard.MechanicalCarPreset"].repeat(1000);
    let liveries = [BLUE, "content/cars/test/presets/blue.visualcarpreset"].repeat(1000);
    let files = car(versions).with("standard.mechanicalcarpreset", version(liveries));
    let scene = scene(&files, TEST_CAR).unwrap();
    assert_eq!((scene.liveries.len(), scene.liveries[0].parts.len()), (1, 2));
}

#[test]
fn limits_what_versions_and_liveries_multiply_to() {
    let versions: Vec<String> = (0..30).map(|at| format!("{at}.mechanicalcarpreset")).collect();
    let liveries: Vec<String> = (0..30).map(|at| format!("{at}.visualcarpreset")).collect();
    let mut files = car(versions.iter().map(String::as_str));
    for path in &versions {
        files = files.with(path, version(liveries.iter().map(String::as_str)));
    }
    for path in &liveries {
        files = files.with(path, message().text(2, path));
    }
    let shown = scene(&files, TEST_CAR).unwrap();
    assert_eq!(shown.liveries.len(), 500);
    assert!(shown.problems.iter().any(|problem| problem.contains("more liveries")), "{:?}", shown.problems);

    // Every livery has a list with the material of every section.
    let sections = (0..300_000).fold(message(), |lod, _| lod.message(4, message()));
    let files = files.with("body.mesh", message().message(5, sections));
    assert!(matches!(scene(&files, TEST_CAR), Err(ModelError::Unsupported(_))));
}

#[test]
fn centres_race_numbers_on_their_place() {
    let style = message().text(4, "digits.texture").message(7, vector(&[1.0, 1.0, 1.0]));
    let style = style.number(8, 200).number(9, 400).number(10, 300).number(11, 20).number(16, 10);
    let place = |style: u64, bone: &str, used: u64| {
        message().number(1, used).number(2, style).text(3, bone).message(4, vector(&[0.0, 0.0, 2.0]))
    };
    // Group 1 has two places, of which a livery picks one; the one in group 2 is switched off.
    let places = message()
        .message(1, place(1, "ROOF", 1))
        .message(1, place(1, "DOOR", 1))
        .message(2, place(1, "DOOR", 0))
        .message(3, place(0, "DOOR", 1));
    let car = message().message(51, style).message(52, places);
    let places = numbers::Places::parse(&message::Message::new(&car.0).unwrap()).unwrap();
    let at = |number: u64, padding: u64| {
        let chosen = message().number(1, 2).number(2, 1).number(3, 1);
        let preset = message().number(13, number).number(14, padding).message(15, chosen);
        let entry = numbers::Entry::parse(&message::Message::new(&preset.0).unwrap()).unwrap();
        places.numbers(&entry, |bone| {
            (bone == "DOOR").then(|| car::transform(&[[1.0, 0.0, 0.0], [0.0; 3], [1.0; 3]]))
        })
    };

    let [two] = &at(34, 0)[..] else { panic!("one number") };
    assert_eq!((&two.digits[..], two.advance, two.start), (&[3, 4][..], 220.0, [302.0, 300.0]));
    assert_eq!(two.matrix[12..15], [1.0, 0.0, 2.0]);
    let [three] = &at(7, 3)[..] else { panic!("one number") };
    assert_eq!((&three.digits[..], three.advance, three.start), (&[0, 0, 7][..], 210.0, [202.0, 300.0]));
    assert!(at(12345, 0).is_empty());
}

#[test]
fn finds_the_car_of_a_preset() {
    let path = "content/cars/ks_a/presets/b.visualcarpreset";
    assert_eq!(car::actor_of(path).unwrap(), r"content\cars\ks_a\ks_a.actor");
    assert!(car::actor_of("b.visualcarpreset").is_err());
    assert!(car::actor_of(r"content\cars").is_err());
}
