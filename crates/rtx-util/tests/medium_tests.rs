use rtx_mat::DiffuseLight;
use rtx_mat::Hit;
use rtx_mat::HitRecord;
use rtx_mat::Isotropic;
use rtx_mat::MaterialInfo;
use rtx_mat::MaterialTable;
use rtx_obj::BvhNode;
use rtx_obj::Instance;
use rtx_obj::Light;
use rtx_obj::Lights;
use rtx_obj::Scene;
use rtx_obj::box_quads;
use rtx_obj::bvh;
use rtx_prim::Color;
use rtx_prim::F;
use rtx_prim::Mat4;
use rtx_prim::Point3;
use rtx_prim::RandState;
use rtx_prim::Range;
use rtx_prim::Ray;
use rtx_prim::Vec3;
use rtx_prim::rand;
use rtx_spectrum::Observer;
use rtx_spectrum::ScaledCurve;
use rtx_tex::SolidTexture;
use rtx_tex::TextureInfo;
use rtx_tex::TextureTable;
use rtx_util::Camera;
use rtx_util::CameraParams;

const DENSITY: F = 0.4;

struct Smoke {
    instances: Vec<Instance>,
    nodes: Vec<BvhNode>,
    lights: Vec<Light>,
    isotropics: Vec<Isotropic>,
    diffuse_lights: Vec<DiffuseLight>,
    solids: Vec<SolidTexture>,
}

impl Smoke {
    fn new(albedo: Color, mut instances: Vec<Instance>, lights: Vec<Light>) -> Self {
        Self {
            nodes: bvh::build(&mut instances),
            instances,
            lights,
            isotropics: vec![Isotropic::new(TextureInfo::solid(0), DENSITY)],
            diffuse_lights: vec![DiffuseLight::from_texture(TextureInfo::solid(1))],
            solids: vec![
                SolidTexture::new(ScaledCurve::reflectance(albedo)),
                SolidTexture::new(ScaledCurve::emission(Color::new(6., 5., 4.))),
            ],
        }
    }

    fn world(&self) -> Scene<'_> {
        Scene {
            instances: &self.instances,
            nodes: &self.nodes,
            isotropics: &self.isotropics,
            ..Default::default()
        }
    }

    fn trace(&self, lights: &[Light], background: Color, bounces: u32, samples: u32) -> Color {
        let camera = Camera::new(CameraParams {
            lookfrom: Point3::new(0., 0., 5.),
            lookat: Point3::ZERO,
            vup: Vec3::Y,
            fov_v: 40.,
            defocus_angle: 0.,
            focus_dist: 5.,
            px_samples: 1,
            max_ray_bounce: bounces,
            img_width: 10,
            img_height: 10,
            background: ScaledCurve::emission(background),
        });
        let materials = MaterialTable {
            isotropics: &self.isotropics,
            diffuse_lights: &self.diffuse_lights,
            ..Default::default()
        };
        let textures = TextureTable {
            solids: &self.solids,
        };

        let mut state: RandState = 0x5eed;
        let mut total = Color::ZERO;
        for _ in 0..samples {
            total += camera.ray_color(
                &mut state,
                &materials,
                &textures,
                &Observer {
                    wavelengths: rtx_spectrum::wavelengths(),
                },
                through(),
                &self.world(),
                &Lights::new(lights),
                0,
            );
        }

        total / samples as F
    }
}

fn through() -> Ray {
    Ray::new(Point3::new(0.1, 0.2, 5.), Vec3::new(0., 0., -3.), 0.)
}

fn cube() -> Instance {
    Instance::cube(
        Point3::splat(-1.),
        Point3::ONE,
        Mat4::IDENTITY,
        MaterialInfo::isotropic(0),
    )
}

#[test]
fn a_solid_cube_is_hit_where_the_box_is() {
    let (min, max) = (Point3::new(-1., -2., 0.), Point3::new(2., 1., 4.));
    let xform = Mat4::from_translation(Vec3::new(1., 0., -2.)) * Mat4::from_rotation_y(0.4);
    let material = MaterialInfo::lambertian(0);

    let mut cube = vec![Instance::cube(min, max, xform, material)];
    let mut sides: Vec<Instance> = box_quads(min, max, xform)
        .into_iter()
        .map(|(q, u, v)| Instance::quad(q, u, v, material))
        .collect();
    let cube_nodes = bvh::build(&mut cube);
    let side_nodes = bvh::build(&mut sides);

    let mut state: RandState = 99;
    let mut hits = 0;

    for _ in 0..5000 {
        let mut coord = || rand::rand_f_range(&mut state, Range::new(-6., 6.));
        let orig = Point3::new(coord(), coord(), coord());
        let ray = Ray::new(orig, Point3::new(coord(), coord(), coord()) - orig, 0.);

        let trace = |instances: &[Instance], nodes: &[BvhNode]| {
            let mut rec = HitRecord::default();
            Scene::new(instances, nodes)
                .hit(&mut 1, &ray, &mut Range::new(0.001, F::MAX), &mut rec)
                .then_some(rec)
        };

        match (trace(&cube, &cube_nodes), trace(&sides, &side_nodes)) {
            (Some(a), Some(b)) => {
                assert!((a.t - b.t).abs() < 1e-4);
                assert!(a.norm.distance(b.norm) < 1e-4);
                assert_eq!(a.front_face, b.front_face);
                hits += 1;
            }
            (None, None) => {}
            (a, b) => panic!("cube hit: {}, box hit: {}", a.is_some(), b.is_some()),
        }
    }

    assert!(hits > 500);
}

#[test]
fn light_through_smoke_falls_off_exponentially() {
    let sphere = Instance::sphere(Point3::ZERO, 1.5, MaterialInfo::isotropic(0));
    let chord = 2. * (1.5f32 * 1.5 - 0.05).sqrt();

    for (instance, depth) in [(cube(), 2.), (sphere, chord)] {
        let smoke = Smoke::new(Color::ONE, vec![instance], vec![]);
        let world = smoke.world();
        let expected = (-DENSITY * depth).exp();

        let samples = 200_000;
        let mut state: RandState = 7;
        let mut camera_rays = 0;
        let mut shadow_rays = 0;

        for _ in 0..samples {
            let mut range = Range::new(0.001, F::MAX);
            let mut rec = HitRecord::default();
            camera_rays += !world.hit(&mut state, &through(), &mut range, &mut rec) as u32;
            shadow_rays += !world.occluded(&mut state, &through(), &range) as u32;
        }

        for through in [camera_rays, shadow_rays] {
            let actual = through as F / samples as F;
            assert!(
                (actual - expected).abs() < 0.005,
                "{actual} of the light passed, expected {expected}"
            );
        }
    }
}

#[test]
fn white_smoke_neither_gains_nor_loses_light() {
    let smoke = Smoke::new(Color::ONE, vec![cube()], vec![]);
    let background = Color::new(0.3, 0.6, 0.9);

    let actual = smoke.trace(&[], background, 1000, 100_000);

    assert!(
        actual.distance(background) < 0.01,
        "{actual} came out of {background}"
    );
}

#[test]
fn aiming_at_the_light_agrees_with_finding_it_by_chance() {
    let (q, u, v) = (
        Point3::new(-2., 3., -2.),
        Vec3::new(4., 0., 0.),
        Vec3::new(0., 0., 4.),
    );
    let material = MaterialInfo::diffuse_light(0);
    let mut panel = Instance::quad(q, u, v, material);
    panel.light_index = 0;

    let smoke = Smoke::new(
        Color::new(0.9, 0.7, 0.5),
        vec![cube(), panel],
        vec![Light::quad(q, u, v, material)],
    );

    let aimed = smoke.trace(&smoke.lights, Color::ZERO, 20, 400_000);
    let chance = smoke.trace(&[], Color::ZERO, 20, 1_600_000);

    for c in 0..3 {
        assert!(aimed[c] > 0.05);
        assert!(
            (aimed[c] - chance[c]).abs() < chance[c] * 0.02,
            "channel {c}: aimed {}, by chance {}",
            aimed[c],
            chance[c]
        );
    }
}
