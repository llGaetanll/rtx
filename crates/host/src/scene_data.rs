use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use rtx_mat::Dielectric;
use rtx_mat::DiffuseLight;
use rtx_mat::Isotropic;
use rtx_mat::Lambertian;
use rtx_mat::MaterialInfo;
use rtx_mat::Metal;
use rtx_mat::material_kind;
use rtx_obj::BvhNode;
use rtx_obj::Instance;
use rtx_obj::Light;
use rtx_obj::box_quads;
use rtx_prim::Color;
use rtx_prim::Mat4;
use rtx_prim::Point3;
use rtx_prim::Vec3;
use rtx_spectrum::Curve;
use rtx_spectrum::ScaledCurve;
use rtx_tex::SolidTexture;
use rtx_tex::TextureInfo;
use serde::Deserialize;

use crate::stl;

/// The parts of a scene the shader reads as push constants.
#[derive(Clone, Copy, Default)]
pub struct SceneInfo {
    /// Light seen by a ray that escapes the scene.
    pub background: ScaledCurve,

    /// Number of lights in the scene.
    pub light_count: u32,
}

/// A scene in the form it is uploaded to the GPU.
#[derive(Default)]
pub struct SceneData {
    /// Light seen by a ray that escapes the scene.
    pub background: ScaledCurve,
    pub instances: Vec<Instance>,
    pub lambertians: Vec<Lambertian>,
    pub metals: Vec<Metal>,
    pub dielectrics: Vec<Dielectric>,
    pub diffuse_lights: Vec<DiffuseLight>,
    pub isotropics: Vec<Isotropic>,
    pub solids: Vec<SolidTexture>,

    /// The emitting surfaces, each of which is also in `instances`.
    pub lights: Vec<Light>,

    /// The hierarchy over `instances`. Adding or reordering instances invalidates it.
    pub bvh: Vec<BvhNode>,
}

impl SceneData {
    /// The parts of the scene that are passed as push constants.
    pub fn info(&self) -> SceneInfo {
        SceneInfo {
            background: self.background,
            light_count: self.lights.len() as u32,
        }
    }

    /// Add a solid color texture and return its index.
    fn solid(&mut self, curve: ScaledCurve) -> u32 {
        self.solids.push(SolidTexture::new(curve));
        (self.solids.len() - 1) as u32
    }

    /// Add a matte material of a solid color.
    fn lambertian(&mut self, color: Color) -> MaterialInfo {
        let tex = self.solid(ScaledCurve::reflectance(color));
        self.lambertians
            .push(Lambertian::from_texture(TextureInfo::solid(tex)));

        MaterialInfo::lambertian((self.lambertians.len() - 1) as u32)
    }

    /// Add a metal material.
    fn metal(&mut self, albedo: Color, fuzz: f32) -> MaterialInfo {
        self.metals.push(Metal::new(Curve::fit(albedo), fuzz));

        MaterialInfo::metal((self.metals.len() - 1) as u32)
    }

    /// Add a clear material with index of refraction `ior`. One with no `dispersion`
    /// bends every wavelength alike.
    fn dielectric(&mut self, ior: f32, dispersion: f32) -> MaterialInfo {
        self.dielectrics.push(Dielectric::new(ior, dispersion));

        MaterialInfo::dielectric((self.dielectrics.len() - 1) as u32)
    }

    /// Add a parallelogram, and a matching light if its material emits.
    fn quad(&mut self, q: Point3, u: Vec3, v: Vec3, material: MaterialInfo) {
        let mut instance = Instance::quad(q, u, v, material);

        if material.kind == material_kind::DIFFUSE_LIGHT {
            self.lights.push(Light::quad(q, u, v, material));
            instance.light_index = (self.lights.len() - 1) as u32;
        }

        self.instances.push(instance);
    }

    /// Add a triangle, and a matching light if its material emits.
    fn triangle(&mut self, a: Point3, b: Point3, c: Point3, material: MaterialInfo) {
        let mut instance = Instance::triangle(a, b, c, material);

        if material.kind == material_kind::DIFFUSE_LIGHT {
            self.lights.push(Light::triangle(a, b, c, material));
            instance.light_index = (self.lights.len() - 1) as u32;
        }

        self.instances.push(instance);
    }

    /// Add an emitting material of a solid color.
    fn diffuse_light(&mut self, color: Color) -> MaterialInfo {
        let tex = self.solid(ScaledCurve::emission(color));
        self.diffuse_lights
            .push(DiffuseLight::from_texture(TextureInfo::solid(tex)));

        MaterialInfo::diffuse_light((self.diffuse_lights.len() - 1) as u32)
    }

    /// Add a medium of a solid color, for a sphere or cube to be filled with.
    fn isotropic(&mut self, color: Color, density: f32) -> MaterialInfo {
        let tex = self.solid(ScaledCurve::reflectance(color));
        self.isotropics
            .push(Isotropic::new(TextureInfo::solid(tex), density));

        MaterialInfo::isotropic((self.isotropics.len() - 1) as u32)
    }
}

/// A scene file as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneFile {
    /// Color seen by a ray that escapes the scene.
    background: [f32; 3],

    /// Materials by the name objects refer to them with.
    materials: BTreeMap<String, MaterialDef>,
    objects: Vec<ObjectDef>,
}

/// A material as written in a scene file.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum MaterialDef {
    Lambertian {
        color: [f32; 3],
    },
    Metal {
        color: [f32; 3],
        fuzz: f32,
    },
    Dielectric {
        ior: f32,

        /// Cauchy's B coefficient, in square micrometers.
        #[serde(default)]
        dispersion: f32,
    },
    DiffuseLight {
        color: [f32; 3],
    },
    Isotropic {
        color: [f32; 3],

        /// Average number of scattering events per unit of distance.
        density: f32,
    },
}

/// An object as written in a scene file. The optional `name` is only used in error
/// messages.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum ObjectDef {
    Sphere {
        #[serde(default)]
        name: Option<String>,
        material: String,
        center: [f32; 3],
        radius: f32,
    },
    Quad {
        #[serde(default)]
        name: Option<String>,
        material: String,
        corner: [f32; 3],
        u: [f32; 3],
        v: [f32; 3],
    },
    Triangle {
        #[serde(default)]
        name: Option<String>,
        material: String,
        vertices: [[f32; 3]; 3],
    },
    Box {
        #[serde(default)]
        name: Option<String>,
        material: String,
        min: [f32; 3],
        max: [f32; 3],

        /// Degrees about the Y axis through the origin, applied before `translate`.
        #[serde(default)]
        rotate_y: f32,
        #[serde(default)]
        translate: [f32; 3],
    },

    /// A solid, which unlike a `Box` can be filled with a medium but cannot emit. It is
    /// placed the same way.
    Cube {
        #[serde(default)]
        name: Option<String>,
        material: String,
        min: [f32; 3],
        max: [f32; 3],
        #[serde(default)]
        rotate_y: f32,
        #[serde(default)]
        translate: [f32; 3],
    },
    Mesh {
        #[serde(default)]
        name: Option<String>,
        material: String,

        /// A binary STL file, relative to the directory of the scene file.
        path: PathBuf,

        /// Applied before `rotate_y` and `translate`, which work as they do for a `Box`.
        #[serde(default = "unscaled")]
        scale: f32,
        #[serde(default)]
        rotate_y: f32,
        #[serde(default)]
        translate: [f32; 3],
    },
}

fn unscaled() -> f32 {
    1.0
}

impl ObjectDef {
    /// The name of the object's material.
    fn material(&self) -> &str {
        match self {
            Self::Sphere { material, .. }
            | Self::Quad { material, .. }
            | Self::Triangle { material, .. }
            | Self::Box { material, .. }
            | Self::Cube { material, .. }
            | Self::Mesh { material, .. } => material,
        }
    }

    /// How to refer to the object in an error: by name, or by its position in the file.
    fn label(&self, index: usize) -> String {
        let (kind, name) = match self {
            Self::Sphere { name, .. } => ("sphere", name),
            Self::Quad { name, .. } => ("quad", name),
            Self::Triangle { name, .. } => ("triangle", name),
            Self::Box { name, .. } => ("box", name),
            Self::Cube { name, .. } => ("cube", name),
            Self::Mesh { name, .. } => ("mesh", name),
        };

        match name {
            Some(name) => format!("{kind} \"{name}\""),
            None => format!("{kind} {index}"),
        }
    }
}

fn point(p: [f32; 3]) -> Point3 {
    Point3::new(p[0], p[1], p[2])
}

fn vector(v: [f32; 3]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}

fn color(c: [f32; 3]) -> Color {
    Color::new(c[0], c[1], c[2])
}

/// Read the scene file at `path` and build the scene it describes.
pub fn load(path: &Path) -> Result<SceneData, Box<dyn Error>> {
    let contents = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
    let file: SceneFile = toml::from_str(&contents)
        .map_err(|e| format!("Failed to parse {}: {}", path.display(), e))?;

    let dir = path.parent().unwrap_or(Path::new(""));

    build(&file, dir).map_err(|e| format!("Scene {}: {}", path.display(), e).into())
}

/// A scene's name: its file name without the extension.
pub fn name_of(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
pub fn toml_stems(dir: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let mut stems: Vec<String> = fs::read_dir(dir)
        .map_err(|e| format!("Failed to read {dir}/: {e}"))?
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            if path.extension()? != "toml" {
                return None;
            }
            path.file_stem()?.to_str().map(str::to_string)
        })
        .collect();

    stems.sort();

    Ok(stems)
}

/// Build the scene a file describes, reading meshes relative to `dir`. Fails on an unknown
/// material, degenerate geometry, a mesh that cannot be read, a scene with no objects, or
/// a material that is out of range or that its object cannot have.
fn build(file: &SceneFile, dir: &Path) -> Result<SceneData, Box<dyn Error>> {
    let mut scene = SceneData {
        background: ScaledCurve::emission(color(file.background)),
        ..Default::default()
    };

    let mut materials: BTreeMap<&str, MaterialInfo> = BTreeMap::new();
    for (name, def) in &file.materials {
        let info = match *def {
            MaterialDef::Lambertian { color: c } => scene.lambertian(color(c)),
            MaterialDef::Metal { color: c, fuzz } => scene.metal(color(c), fuzz),
            MaterialDef::Dielectric { ior, dispersion } => {
                if dispersion < 0.0 {
                    return Err(format!("material \"{name}\" has a negative dispersion").into());
                }
                scene.dielectric(ior, dispersion)
            }
            MaterialDef::DiffuseLight { color: c } => scene.diffuse_light(color(c)),
            MaterialDef::Isotropic { color: c, density } => {
                if density <= 0.0 {
                    return Err(format!("material \"{name}\" needs a positive density").into());
                }
                scene.isotropic(color(c), density)
            }
        };
        materials.insert(name.as_str(), info);
    }

    for (index, object) in file.objects.iter().enumerate() {
        let material = *materials.get(object.material()).ok_or_else(|| {
            format!(
                "{} uses unknown material \"{}\". Defined materials: {}",
                object.label(index),
                object.material(),
                materials.keys().copied().collect::<Vec<_>>().join(", ")
            )
        })?;

        let solid = matches!(object, ObjectDef::Sphere { .. } | ObjectDef::Cube { .. });
        if material.kind == material_kind::ISOTROPIC && !solid {
            return Err(format!(
                "{} cannot hold an isotropic material, which has to fill a solid. \
                 Only spheres and cubes can.",
                object.label(index)
            )
            .into());
        }

        match *object {
            ObjectDef::Sphere { center, radius, .. } => {
                if radius <= 0.0 {
                    return Err(format!("{} needs a positive radius", object.label(index)).into());
                }
                if material.kind == material_kind::DIFFUSE_LIGHT {
                    return Err(format!(
                        "{} is an emissive sphere, which cannot be sampled as a light yet. \
                         Only quads, triangles and boxes can emit.",
                        object.label(index)
                    )
                    .into());
                }
                scene
                    .instances
                    .push(Instance::sphere(point(center), radius, material));
            }
            ObjectDef::Quad { corner, u, v, .. } => {
                let (u, v) = (vector(u), vector(v));
                if u.cross(v).length_squared() == 0.0 {
                    return Err(format!(
                        "{} has parallel edges, so it has no surface",
                        object.label(index)
                    )
                    .into());
                }
                scene.quad(point(corner), u, v, material);
            }
            ObjectDef::Triangle { vertices, .. } => {
                let [a, b, c] = vertices.map(point);
                if (b - a).cross(c - a).length_squared() == 0.0 {
                    return Err(format!(
                        "{} has its vertices in a line, so it has no surface",
                        object.label(index)
                    )
                    .into());
                }
                scene.triangle(a, b, c, material);
            }
            ObjectDef::Box {
                min,
                max,
                rotate_y,
                translate,
                ..
            } => {
                let (min, max) = (point(min), point(max));
                if (max - min).min_element() <= 0.0 {
                    return Err(format!(
                        "{} needs a max corner greater than its min on every axis",
                        object.label(index)
                    )
                    .into());
                }
                let transform = Mat4::from_translation(vector(translate))
                    * Mat4::from_rotation_y(rotate_y.to_radians());

                for (q, u, v) in box_quads(min, max, transform) {
                    scene.quad(q, u, v, material);
                }
            }
            ObjectDef::Cube {
                min,
                max,
                rotate_y,
                translate,
                ..
            } => {
                let (min, max) = (point(min), point(max));
                if (max - min).min_element() <= 0.0 {
                    return Err(format!(
                        "{} needs a max corner greater than its min on every axis",
                        object.label(index)
                    )
                    .into());
                }
                if material.kind == material_kind::DIFFUSE_LIGHT {
                    return Err(format!(
                        "{} is an emissive cube, which cannot be sampled as a light. \
                         Use a box instead.",
                        object.label(index)
                    )
                    .into());
                }
                let transform = Mat4::from_translation(vector(translate))
                    * Mat4::from_rotation_y(rotate_y.to_radians());

                scene
                    .instances
                    .push(Instance::cube(min, max, transform, material));
            }
            ObjectDef::Mesh {
                ref path,
                scale,
                rotate_y,
                translate,
                ..
            } => {
                if scale <= 0.0 {
                    return Err(format!("{} needs a positive scale", object.label(index)).into());
                }
                let triangles = stl::load(&dir.join(path))
                    .map_err(|e| format!("{}: {e}", object.label(index)))?;
                let transform = Mat4::from_translation(vector(translate))
                    * Mat4::from_rotation_y(rotate_y.to_radians())
                    * Mat4::from_scale(Vec3::splat(scale));

                let before = scene.instances.len();
                for triangle in &triangles {
                    let [a, b, c] = triangle.map(|p| transform.transform_point3(p));
                    if (b - a).cross(c - a).length_squared() > 0.0 {
                        scene.triangle(a, b, c, material);
                    }
                }

                let added = scene.instances.len() - before;
                if added == 0 {
                    return Err(format!("{} has no surface", object.label(index)).into());
                }
                log::debug!(
                    "{}: {added} triangles, {} skipped for having no surface",
                    object.label(index),
                    triangles.len() - added
                );
            }
        }
    }

    if scene.instances.is_empty() {
        return Err("has no objects".into());
    }

    scene.bvh = rtx_obj::bvh::build(&mut scene.instances);

    let leaves = scene.bvh.iter().filter(|n| n.is_leaf()).count();
    let deepest = scene.bvh.iter().map(|n| n.count).max().unwrap_or(0);
    log::debug!(
        "bvh: {} instances, {} nodes, {leaves} leaves, largest leaf {deepest}",
        scene.instances.len(),
        scene.bvh.len(),
    );

    Ok(scene)
}

#[cfg(test)]
mod tests {
    use rtx_obj::primitive_kind;

    use super::*;

    const SCENES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scenes");

    fn scene_names() -> Vec<String> {
        toml_stems(SCENES).expect("scenes/ is unreadable")
    }

    fn load_named(name: &str) -> Result<SceneData, Box<dyn Error>> {
        load(&PathBuf::from(SCENES).join(format!("{name}.toml")))
    }

    #[test]
    fn every_scene_file_loads() {
        for name in scene_names() {
            let scene = load_named(&name).unwrap_or_else(|e| panic!("{e}"));
            assert!(!scene.instances.is_empty(), "{name} built no instances");
        }
    }

    #[test]
    fn material_references_are_in_range() {
        use rtx_mat::material_kind;

        for name in scene_names() {
            let scene = load_named(&name).unwrap();

            for instance in &scene.instances {
                let index = instance.material.index as usize;
                let len = match instance.material.kind {
                    material_kind::LAMBERTIAN => scene.lambertians.len(),
                    material_kind::METAL => scene.metals.len(),
                    material_kind::DIELECTRIC => scene.dielectrics.len(),
                    material_kind::DIFFUSE_LIGHT => scene.diffuse_lights.len(),
                    material_kind::ISOTROPIC => scene.isotropics.len(),
                    other => panic!("{name} uses unknown material kind {other}"),
                };

                assert!(index < len, "{name} references material {index} of {len}");
            }
        }
    }

    fn parse(source: &str) -> Result<SceneData, Box<dyn Error>> {
        build(&toml::from_str(source)?, Path::new(SCENES))
    }

    const ONE_SPHERE: &str = r#"
        background = [0.0, 0.0, 0.0]
        [materials.red]
        type = "lambertian"
        color = [1.0, 0.0, 0.0]
        [[objects]]
        type = "sphere"
        material = "red"
        center = [0.0, 0.0, 0.0]
        radius = 1.0
    "#;

    #[test]
    fn a_box_becomes_six_quads() {
        let source = r#"
            background = [0.0, 0.0, 0.0]
            [materials.white]
            type = "lambertian"
            color = [1.0, 1.0, 1.0]
            [[objects]]
            type = "box"
            material = "white"
            min = [0.0, 0.0, 0.0]
            max = [1.0, 1.0, 1.0]
        "#;

        assert_eq!(parse(source).unwrap().instances.len(), 6);
    }

    #[test]
    fn a_missing_material_names_the_object() {
        let source = ONE_SPHERE.replace("material = \"red\"", "material = \"blue\"");
        let error = match parse(&source) {
            Ok(_) => panic!("an object with no material was accepted"),
            Err(e) => e.to_string(),
        };

        assert!(error.contains("blue"), "{error}");
        assert!(error.contains("red"), "{error}");
    }

    #[test]
    fn a_degenerate_quad_is_rejected() {
        let source = r#"
            background = [0.0, 0.0, 0.0]
            [materials.white]
            type = "lambertian"
            color = [1.0, 1.0, 1.0]
            [[objects]]
            type = "quad"
            material = "white"
            corner = [0.0, 0.0, 0.0]
            u = [1.0, 0.0, 0.0]
            v = [2.0, 0.0, 0.0]
        "#;

        assert!(parse(source).is_err());
    }

    const ONE_TRIANGLE: &str = r#"
        background = [0.0, 0.0, 0.0]
        [materials.glow]
        type = "diffuse_light"
        color = [4.0, 4.0, 4.0]
        [[objects]]
        type = "triangle"
        material = "glow"
        vertices = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 3.0, 0.0]]
    "#;

    #[test]
    fn an_emissive_triangle_becomes_one_light() {
        let scene = parse(ONE_TRIANGLE).unwrap();

        assert_eq!(scene.instances.len(), 1);
        assert_eq!(scene.instances[0].light_index, 0);
        assert_eq!(scene.lights.len(), 1);
        assert_eq!(scene.lights[0].area, 3.0);
        assert_eq!(scene.lights[0].norm(), Vec3::Z);
    }

    #[test]
    fn a_degenerate_triangle_is_rejected() {
        let source = ONE_TRIANGLE.replace("[0.0, 3.0, 0.0]", "[4.0, 0.0, 0.0]");

        assert!(parse(&source).is_err());
    }

    const ONE_MESH: &str = r#"
        background = [0.0, 0.0, 0.0]
        [materials.clay]
        type = "lambertian"
        color = [1.0, 1.0, 1.0]
        [[objects]]
        type = "mesh"
        material = "clay"
        path = "../meshes/teapot.stl"
        scale = 2.0
        rotate_y = 90.0
        translate = [10.0, 0.0, 0.0]
    "#;

    #[test]
    fn a_mesh_is_scaled_then_rotated_then_moved() {
        let scene = parse(ONE_MESH).unwrap();
        let root = &scene.bvh[0];

        let expected_min = [10.0 - 2.0 * 2.901455, -2.0 * 0.709896, -2.0 * 1.45];
        let expected_max = [10.0 - 2.0 * 1.098545, 2.0 * 0.709896, 2.0 * 1.45];

        for axis in 0..3 {
            assert!((root.min[axis] - expected_min[axis]).abs() < 1e-3);
            assert!((root.max[axis] - expected_max[axis]).abs() < 1e-3);
        }
    }

    #[test]
    fn a_missing_mesh_names_the_file() {
        let error = match parse(&ONE_MESH.replace("teapot", "kettle")) {
            Ok(_) => panic!("a mesh with no file was accepted"),
            Err(e) => e.to_string(),
        };

        assert!(error.contains("kettle.stl"), "{error}");
    }

    const SMOKE: &str = r#"
        background = [0.0, 0.0, 0.0]
        [materials.smoke]
        type = "isotropic"
        color = [1.0, 1.0, 1.0]
        density = 0.5
        [[objects]]
        type = "cube"
        material = "smoke"
        min = [0.0, 0.0, 0.0]
        max = [1.0, 2.0, 3.0]
    "#;

    #[test]
    fn a_cube_of_smoke_is_one_instance() {
        let scene = parse(SMOKE).unwrap();

        assert_eq!(scene.instances.len(), 1);
        assert_eq!(scene.instances[0].kind, primitive_kind::CUBE);
        assert_eq!(scene.isotropics[0].density(), 0.5);
    }

    #[test]
    fn smoke_has_to_fill_a_solid() {
        assert!(parse(&SMOKE.replace("\"cube\"", "\"box\"")).is_err());
        assert!(parse(&SMOKE.replace("0.5", "0.0")).is_err());
    }

    #[test]
    fn an_unknown_field_is_rejected() {
        let source = ONE_SPHERE.replace("radius = 1.0", "radius = 1.0\nradius2 = 2.0");

        assert!(parse(&source).is_err());
    }

    #[test]
    fn the_cornell_panel_becomes_one_light() {
        let scene = load_named("cornell_box").unwrap();

        assert_eq!(scene.lights.len(), 1);

        let light = &scene.lights[0];
        assert_eq!(light.area, 130.0 * 105.0);

        assert_eq!(light.norm(), Vec3::new(0.0, -1.0, 0.0));
    }

    #[test]
    fn emitters_and_lights_refer_to_each_other() {
        for name in scene_names() {
            let scene = load_named(&name).unwrap();

            let emitters = scene
                .instances
                .iter()
                .filter(|i| i.material.kind == material_kind::DIFFUSE_LIGHT)
                .count();

            assert_eq!(
                emitters,
                scene.lights.len(),
                "{name} has {emitters} emitting instances but {} lights",
                scene.lights.len()
            );

            for instance in &scene.instances {
                let emits = instance.material.kind == material_kind::DIFFUSE_LIGHT;
                let linked = instance.light_index != rtx_obj::NOT_A_LIGHT;

                assert_eq!(emits, linked, "{name} has an emitter that is not a light");

                if linked {
                    assert!(
                        (instance.light_index as usize) < scene.lights.len(),
                        "{name} points at light {} of {}",
                        instance.light_index,
                        scene.lights.len()
                    );
                }
            }
        }
    }

    #[test]
    fn an_emissive_box_becomes_six_lights() {
        let source = r#"
            background = [0.0, 0.0, 0.0]
            [materials.glow]
            type = "diffuse_light"
            color = [4.0, 4.0, 4.0]
            [[objects]]
            type = "box"
            material = "glow"
            min = [0.0, 0.0, 0.0]
            max = [1.0, 2.0, 3.0]
        "#;

        let scene = parse(source).unwrap();

        assert_eq!(scene.instances.len(), 6);
        assert_eq!(scene.lights.len(), 6);

        let total: f32 = scene.lights.iter().map(|l| l.area).sum();
        assert_eq!(total, 2.0 * (1.0 * 2.0 + 1.0 * 3.0 + 2.0 * 3.0));
    }

    #[test]
    fn an_emissive_sphere_is_rejected_by_name() {
        let source = r#"
            background = [0.0, 0.0, 0.0]
            [materials.glow]
            type = "diffuse_light"
            color = [4.0, 4.0, 4.0]
            [[objects]]
            name = "the sun"
            type = "sphere"
            material = "glow"
            center = [0.0, 0.0, 0.0]
            radius = 1.0
        "#;

        let error = match parse(source) {
            Ok(_) => panic!("an emissive sphere was accepted"),
            Err(e) => e.to_string(),
        };

        assert!(error.contains("the sun"), "{error}");
        assert!(error.contains("sphere"), "{error}");
    }
}
