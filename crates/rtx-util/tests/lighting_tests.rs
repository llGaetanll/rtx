use rtx_mat::DiffuseLight;
use rtx_mat::Lambertian;
use rtx_mat::MaterialInfo;
use rtx_mat::MaterialTable;
use rtx_mat::Metal;
use rtx_obj::BvhNode;
use rtx_obj::Instance;
use rtx_obj::Light;
use rtx_obj::Lights;
use rtx_obj::Scene;
use rtx_prim::Color;
use rtx_prim::KindSet;
use rtx_prim::Point3;
use rtx_prim::RandState;
use rtx_prim::Ray;
use rtx_prim::Vec3;
use rtx_spectrum::Curve;
use rtx_spectrum::Observer;
use rtx_spectrum::ScaledCurve;
use rtx_spectrum::WAVELENGTH_COUNT;
use rtx_tex::SolidTexture;
use rtx_tex::TextureInfo;
use rtx_tex::TextureTable;
use rtx_util::Camera;
use rtx_util::CameraParams;

fn observer() -> Observer<'static> {
    Observer {
        wavelengths: rtx_spectrum::wavelengths(),
    }
}

struct Fixture {
    instances: Vec<Instance>,

    bvh: Vec<BvhNode>,
    lights: Vec<Light>,
    lambertians: Vec<Lambertian>,
    metals: Vec<Metal>,
    diffuse_lights: Vec<DiffuseLight>,
    solids: Vec<SolidTexture>,

    albedo: Color,
    emitted: Color,

    light_q: Point3,
    light_u: Vec3,
    light_v: Vec3,
}

const FLOOR_SIZE: f32 = 40.0;

impl Fixture {
    fn new(height: f32, size: f32, specular_floor: bool) -> Self {
        let albedo = Color::new(0.8, 0.6, 0.4);
        let emitted = Color::new(7.0, 5.0, 3.0);

        let solids = vec![
            SolidTexture::new(ScaledCurve::reflectance(albedo)),
            SolidTexture::new(ScaledCurve::emission(emitted)),
        ];
        let lambertians = vec![Lambertian::from_texture(TextureInfo::solid(0))];
        let metals = vec![Metal::new(Curve::fit(albedo), 0.0)];
        let diffuse_lights = vec![DiffuseLight::from_texture(TextureInfo::solid(1))];

        let floor_material = if specular_floor {
            MaterialInfo::metal(0)
        } else {
            MaterialInfo::lambertian(0)
        };
        let light_material = MaterialInfo::diffuse_light(0);

        let floor = Instance::quad(
            Point3::new(-FLOOR_SIZE / 2., 0., -FLOOR_SIZE / 2.),
            Vec3::new(FLOOR_SIZE, 0., 0.),
            Vec3::new(0., 0., FLOOR_SIZE),
            floor_material,
        );

        let light_q = Point3::new(-size / 2., height, -size / 2.);
        let light_u = Vec3::new(size, 0., 0.);
        let light_v = Vec3::new(0., 0., size);

        let mut panel = Instance::quad(light_q, light_u, light_v, light_material);
        panel.light_index = 0;

        let mut instances = vec![floor, panel];
        let bvh = rtx_obj::bvh::build(&mut instances);

        Self {
            instances,
            bvh,
            lights: vec![Light::quad(light_q, light_u, light_v, light_material)],
            lambertians,
            metals,
            diffuse_lights,
            solids,
            albedo,
            emitted,
            light_q,
            light_u,
            light_v,
        }
    }

    fn add(&mut self, instance: Instance) {
        self.instances.push(instance);
        self.bvh = rtx_obj::bvh::build(&mut self.instances);
    }

    fn tables(&self) -> (MaterialTable<'_>, TextureTable<'_>, Scene<'_>, Lights<'_>) {
        (
            MaterialTable {
                lambertians: &self.lambertians,
                metals: &self.metals,
                dielectrics: &[],
                diffuse_lights: &self.diffuse_lights,
                isotropics: &[],
                kinds: KindSet::ALL,
            },
            TextureTable {
                solids: &self.solids,
            },
            Scene::new(&self.instances, &self.bvh),
            Lights::new(&self.lights),
        )
    }

    fn reflected(&self) -> Color {
        let albedo = ScaledCurve::reflectance(self.albedo);
        let emitted = ScaledCurve::emission(self.emitted);

        (0..WAVELENGTH_COUNT)
            .map(|i| {
                let picked = observer().wavelengths_at(i);
                let light = albedo.at(picked.micrometers) * emitted.at(picked.micrometers);
                observer().color(&picked, light)
            })
            .sum::<Color>()
            / WAVELENGTH_COUNT as f32
    }

    fn direct_light_at(&self, p: Point3) -> Color {
        const STEPS: usize = 400;

        let up = Vec3::new(0., 1., 0.);
        let light_norm = Vec3::new(0., -1., 0.);
        let cell = self.light_u.cross(self.light_v).length() / (STEPS * STEPS) as f32;

        let mut total = 0.;

        for i in 0..STEPS {
            for j in 0..STEPS {
                let a = (i as f32 + 0.5) / STEPS as f32;
                let b = (j as f32 + 0.5) / STEPS as f32;

                let on_light = self.light_q + a * self.light_u + b * self.light_v;
                let to_light = on_light - p;
                let dist_squared = to_light.length_squared();
                let dir = to_light / dist_squared.sqrt();

                let cos_surface = up.dot(dir);
                let cos_light = light_norm.dot(-dir);

                if cos_surface > 0. && cos_light > 0. {
                    total += cos_surface * cos_light / dist_squared * cell;
                }
            }
        }

        self.reflected() * total / core::f32::consts::PI
    }
}

fn camera(max_ray_bounce: u32) -> Camera {
    Camera::new(CameraParams {
        lookfrom: Point3::new(0., 10., 30.),
        lookat: Point3::ZERO,
        vup: Vec3::new(0., 1., 0.),
        fov_v: 40.0,
        defocus_angle: 0.0,
        focus_dist: 30.0,
        px_samples: 1,
        max_ray_bounce,
        img_width: 100,
        img_height: 100,
        background: ScaledCurve::default(),
    })
}

fn trace(fixture: &Fixture, ray: Ray, bounces: u32, samples: u32, seed: RandState) -> Color {
    let (mat_table, tex_table, world, lights) = fixture.tables();
    let cam = camera(bounces);

    let mut state = seed;
    let mut total = Vec3::ZERO;

    for _ in 0..samples {
        total += cam.ray_color(
            &mut state,
            &mat_table,
            &tex_table,
            &observer(),
            ray,
            &world,
            &lights,
            0,
        );
    }

    total / samples as f32
}

fn down() -> Ray {
    Ray::new(Point3::new(0., 1., 0.), Vec3::new(0., -1., 0.), 0.)
}

#[test]
fn direct_lighting_matches_the_integral_over_the_light() {
    let fixture = Fixture::new(20.0, 12.0, false);

    let expected = fixture.direct_light_at(Point3::ZERO);
    let actual = trace(&fixture, down(), 1, 200_000, 0x5eed);

    for c in 0..3 {
        let (e, a) = (expected[c], actual[c]);
        assert!(
            (a - e).abs() < e * 0.01,
            "channel {c}: rendered {a}, integral says {e}"
        );
    }
}

#[test]
fn direct_lighting_matches_the_integral_for_a_large_close_light() {
    let fixture = Fixture::new(6.0, 30.0, false);

    let expected = fixture.direct_light_at(Point3::ZERO);
    let actual = trace(&fixture, down(), 1, 200_000, 0xabcd);

    for c in 0..3 {
        let (e, a) = (expected[c], actual[c]);
        assert!(
            (a - e).abs() < e * 0.01,
            "channel {c}: rendered {a}, integral says {e}"
        );
    }
}

#[test]
fn a_sphere_light_matches_the_exact_result() {
    for (height, radius) in [(20.0, 0.5), (10.0, 4.0), (5.0, 4.5)] {
        let mut fixture = Fixture::new(20.0, 12.0, false);
        let center = Point3::new(0., height, 0.);
        let material = MaterialInfo::diffuse_light(0);

        fixture.instances.retain(|i| i.light_index != 0);
        fixture.lights = vec![Light::sphere(center, radius, material)];
        let mut ball = Instance::sphere(center, radius, material);
        ball.light_index = 0;
        fixture.add(ball);

        let eye = Point3::new(1., 0.25, 0.);
        let actual = trace(
            &fixture,
            Ray::new(eye, Point3::ZERO - eye, 0.),
            1,
            200_000,
            0x51ed,
        );
        let expected = fixture.reflected() * (radius / height) * (radius / height);

        for c in 0..3 {
            let (e, a) = (expected[c], actual[c]);
            assert!(
                (a - e).abs() < e * 0.01,
                "radius {radius} at {height}, channel {c}: rendered {a}, exact is {e}"
            );
        }
    }
}

#[test]
fn a_mirror_takes_the_light_it_reflects_whole() {
    let fixture = Fixture::new(20.0, 12.0, true);

    let actual = trace(&fixture, down(), 1, 100_000, 0x1234);
    let expected = fixture.reflected();

    for c in 0..3 {
        assert!(
            (actual[c] - expected[c]).abs() < expected[c] * 0.01,
            "channel {c}: mirror returned {}, panel emits {}",
            actual[c],
            expected[c]
        );
    }
}

#[test]
fn a_blocker_between_surface_and_light_casts_a_shadow() {
    let mut fixture = Fixture::new(20.0, 12.0, false);

    fixture.add(Instance::quad(
        Point3::new(-15., 15., -15.),
        Vec3::new(30., 0., 0.),
        Vec3::new(0., 0., 30.),
        MaterialInfo::lambertian(0),
    ));

    let actual = trace(&fixture, down(), 1, 20_000, 0x77);

    assert_eq!(
        actual,
        Color::ZERO,
        "light reached a fully shadowed point: {actual:?}"
    );
}

#[test]
fn a_scene_with_no_lights_is_untouched_by_the_light_sampling() {
    let fixture = Fixture::new(20.0, 12.0, false);

    let (mat_table, tex_table, world, _) = fixture.tables();
    let cam = camera(4);

    const SAMPLES: u32 = 400_000;

    let with_lights = trace(&fixture, down(), 4, SAMPLES, 0x333);

    let none: [Light; 0] = [];
    let mut state: RandState = 0x333;
    let mut total = Vec3::ZERO;
    for _ in 0..SAMPLES {
        total += cam.ray_color(
            &mut state,
            &mat_table,
            &tex_table,
            &observer(),
            down(),
            &world,
            &Lights::new(&none),
            0,
        );
    }
    let without = total / SAMPLES as f32;

    assert_ne!(with_lights, without);

    for c in 0..3 {
        let (a, b) = (with_lights[c], without[c]);
        assert!(
            (a - b).abs() < a * 0.02,
            "channel {c}: {a} with lights, {b} without"
        );
    }
}
