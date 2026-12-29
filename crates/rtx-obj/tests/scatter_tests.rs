use std::f32::consts::FRAC_1_SQRT_2;

use rtx_mat::Dielectric;
use rtx_mat::Hit;
use rtx_mat::HitRecord;
use rtx_mat::Lambertian;
use rtx_mat::Material;
use rtx_mat::Metal;
use rtx_obj::Instance;
use rtx_obj::Scene;
use rtx_obj::bvh;
use rtx_prim::Color;
use rtx_prim::Range;
use rtx_prim::Ray;
use rtx_prim::Vec3;
use rtx_prim::rand;
use rtx_spectrum::Curve;
use rtx_spectrum::ScaledCurve;
use rtx_spectrum::Spectrum;
use rtx_spectrum::Wavelengths;
use rtx_tex::SolidTexture;
use rtx_tex::TextureInfo;
use rtx_tex::TextureTable;

fn hit_instance(instance: &Instance, ray: &Ray) -> Option<HitRecord> {
    let mut instances = vec![*instance];
    let nodes = bvh::build(&mut instances);

    let mut rec = HitRecord::default();
    let mut t_range = Range::new(0.001, f32::MAX);

    Scene::new(&instances, &nodes)
        .hit(&mut 1, ray, &mut t_range, &mut rec)
        .then_some(rec)
}

fn light() -> Wavelengths {
    Wavelengths {
        micrometers: Spectrum::new(0.45, 0.52, 0.58, 0.65),
        index: 0,
        single: false,
    }
}

fn approx_eq(a: Vec3, b: Vec3, epsilon: f32) -> bool {
    (a - b).length() < epsilon
}

#[test]
fn test_metal_reflection_45_degrees() {
    let instance = Instance::sphere(Vec3::ZERO, 1.0, Default::default());

    let ray_origin = Vec3::new(-1.0, 0.0, -2.0);
    let hit_point = Vec3::new(0.0, 0.0, -1.0);
    let ray_dir = (hit_point - ray_origin).normalize();
    let ray = Ray::new(ray_origin, ray_dir, 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit sphere");

    let expected_p = Vec3::new(0.0, 0.0, -1.0);
    let expected_norm = Vec3::new(0.0, 0.0, -1.0);
    assert!(
        approx_eq(rec.p, expected_p, 0.0001),
        "Hit point: expected {:?}, got {:?}",
        expected_p,
        rec.p
    );
    assert!(
        approx_eq(rec.norm, expected_norm, 0.0001),
        "Normal: expected {:?}, got {:?}",
        expected_norm,
        rec.norm
    );

    let metal = Metal::new(Curve::fit(Color::ONE), 0.0);
    let solids = [SolidTexture::new(ScaledCurve::reflectance(Color::splat(
        0.5,
    )))];
    let tex_table = TextureTable { solids: &solids };
    let mut state = rand::init_state();
    let mut scattered = Ray::default();
    let mut attenuation = Spectrum::default();

    let did_scatter = metal.scatter(
        &mut state,
        &tex_table,
        &mut light(),
        &ray,
        &rec,
        &mut scattered,
        &mut attenuation,
    );

    assert!(did_scatter, "Metal should scatter");

    let reflected = scattered.dir().normalize();
    let expected = Vec3::new(FRAC_1_SQRT_2, 0.0, -FRAC_1_SQRT_2);
    assert!(
        approx_eq(reflected, expected, 0.0001),
        "Reflected: expected {expected:?}, got {reflected:?}"
    );
}

#[test]
fn test_metal_reflection_grazing_angle() {
    let instance = Instance::sphere(Vec3::ZERO, 1.0, Default::default());

    let ray_origin = Vec3::new(-2.0, 0.0, 0.0);
    let ray_dir = Vec3::new(1.0, 0.0, 0.0);
    let ray = Ray::new(ray_origin, ray_dir, 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit sphere");

    let expected_p = Vec3::new(-1.0, 0.0, 0.0);
    let expected_norm = Vec3::new(-1.0, 0.0, 0.0);
    assert!(
        approx_eq(rec.p, expected_p, 0.0001),
        "Hit point: expected {:?}, got {:?}",
        expected_p,
        rec.p
    );
    assert!(
        approx_eq(rec.norm, expected_norm, 0.0001),
        "Normal: expected {:?}, got {:?}",
        expected_norm,
        rec.norm
    );

    let metal = Metal::new(Curve::fit(Color::ONE), 0.0);
    let solids = [SolidTexture::new(ScaledCurve::reflectance(Color::splat(
        0.5,
    )))];
    let tex_table = TextureTable { solids: &solids };
    let mut state = rand::init_state();
    let mut scattered = Ray::default();
    let mut attenuation = Spectrum::default();

    let did_scatter = metal.scatter(
        &mut state,
        &tex_table,
        &mut light(),
        &ray,
        &rec,
        &mut scattered,
        &mut attenuation,
    );

    assert!(did_scatter, "Metal should scatter");

    let reflected = scattered.dir().normalize();
    let expected = Vec3::new(-1.0, 0.0, 0.0);
    assert!(
        approx_eq(reflected, expected, 0.0001),
        "Reflected: expected {expected:?}, got {reflected:?}"
    );
}

#[test]
fn test_metal_fuzz_affects_direction() {
    let instance = Instance::sphere(Vec3::ZERO, 1.0, Default::default());

    let ray = Ray::new(Vec3::new(0.0, 0.0, -2.0), Vec3::new(0.0, 0.0, 1.0), 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit sphere");

    let expected_p = Vec3::new(0.0, 0.0, -1.0);
    let expected_norm = Vec3::new(0.0, 0.0, -1.0);
    assert!(
        approx_eq(rec.p, expected_p, 0.0001),
        "Hit point: expected {:?}, got {:?}",
        expected_p,
        rec.p
    );
    assert!(
        approx_eq(rec.norm, expected_norm, 0.0001),
        "Normal: expected {:?}, got {:?}",
        expected_norm,
        rec.norm
    );

    let metal_smooth = Metal::new(Curve::fit(Color::ONE), 0.0);
    let solids = [SolidTexture::new(ScaledCurve::reflectance(Color::splat(
        0.5,
    )))];
    let tex_table = TextureTable { solids: &solids };
    let mut state1 = rand::init_state();
    let mut scattered1 = Ray::default();
    let mut attenuation1 = Spectrum::default();

    metal_smooth.scatter(
        &mut state1,
        &tex_table,
        &mut light(),
        &ray,
        &rec,
        &mut scattered1,
        &mut attenuation1,
    );

    let metal_fuzzy = Metal::new(Curve::fit(Color::ONE), 0.5);
    let mut state2 = rand::init_state();
    let mut scattered2 = Ray::default();
    let mut attenuation2 = Spectrum::default();

    metal_fuzzy.scatter(
        &mut state2,
        &tex_table,
        &mut light(),
        &ray,
        &rec,
        &mut scattered2,
        &mut attenuation2,
    );

    let dir1 = scattered1.dir().normalize();
    let dir2 = scattered2.dir().normalize();

    let expected_smooth = Vec3::new(0.0, 0.0, -1.0);
    assert!(
        approx_eq(dir1, expected_smooth, 0.0001),
        "Smooth reflection: expected {expected_smooth:?}, got {dir1:?}"
    );

    let expected_fuzzy = Vec3::new(0.4912008, 0.008160583, -0.8710082);
    assert!(
        approx_eq(dir2, expected_fuzzy, 0.0001),
        "Fuzzy reflection: expected {expected_fuzzy:?}, got {dir2:?}"
    );
}

#[test]
fn test_dielectric_refraction_entering_glass() {
    let instance = Instance::sphere(Vec3::ZERO, 1.0, Default::default());

    let ray_origin = Vec3::new(-1.0, 1.0, -2.0);
    let hit_point = Vec3::new(0.0, 0.0, -1.0);
    let ray_dir = (hit_point - ray_origin).normalize();
    let ray = Ray::new(ray_origin, ray_dir, 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit sphere");

    let expected_p = Vec3::new(0.0, 0.0, -1.0);
    let expected_norm = Vec3::new(0.0, 0.0, -1.0);
    assert!(
        rec.front_face,
        "Should be entering the material (front_face = true)"
    );
    assert!(
        approx_eq(rec.p, expected_p, 0.0001),
        "Hit point: expected {:?}, got {:?}",
        expected_p,
        rec.p
    );
    assert!(
        approx_eq(rec.norm, expected_norm, 0.0001),
        "Normal: expected {:?}, got {:?}",
        expected_norm,
        rec.norm
    );

    let glass = Dielectric::new(1.5, 0.0);
    let solids = [SolidTexture::new(ScaledCurve::reflectance(Color::splat(
        0.5,
    )))];
    let tex_table = TextureTable { solids: &solids };
    let mut state = 12345u32;
    let mut scattered = Ray::default();
    let mut attenuation = Spectrum::default();

    let did_scatter = glass.scatter(
        &mut state,
        &tex_table,
        &mut light(),
        &ray,
        &rec,
        &mut scattered,
        &mut attenuation,
    );

    assert!(did_scatter, "Dielectric should always scatter");

    let refracted = scattered.dir().normalize();
    let expected = Vec3::new(0.38490024, -0.38490024, 0.83887047);
    assert!(
        approx_eq(refracted, expected, 0.0001),
        "Refracted: expected {expected:?}, got {refracted:?}"
    );
}

#[test]
fn test_dielectric_refraction_exiting_glass() {
    let instance = Instance::sphere(Vec3::ZERO, 1.0, Default::default());

    let ray_origin = Vec3::new(0.0, 0.0, 0.0);
    let ray_dir = Vec3::new(0.3, 0.0, 1.0).normalize();
    let ray = Ray::new(ray_origin, ray_dir, 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit sphere from inside");

    assert!(
        !rec.front_face,
        "Should be exiting the material (front_face = false)"
    );

    let expected_p = Vec3::new(0.2873479, 0.0, 0.9578263);
    let expected_norm = Vec3::new(-0.2873479, 0.0, -0.9578263);
    assert!(
        approx_eq(rec.p, expected_p, 0.0001),
        "Hit point: expected {:?}, got {:?}",
        expected_p,
        rec.p
    );
    assert!(
        approx_eq(rec.norm, expected_norm, 0.0001),
        "Normal: expected {:?}, got {:?}",
        expected_norm,
        rec.norm
    );

    let glass = Dielectric::new(1.5, 0.0);
    let solids = [SolidTexture::new(ScaledCurve::reflectance(Color::splat(
        0.5,
    )))];
    let tex_table = TextureTable { solids: &solids };
    let mut state = 12345u32;
    let mut scattered = Ray::default();
    let mut attenuation = Spectrum::default();

    let did_scatter = glass.scatter(
        &mut state,
        &tex_table,
        &mut light(),
        &ray,
        &rec,
        &mut scattered,
        &mut attenuation,
    );

    assert!(did_scatter, "Dielectric should always scatter");

    let refracted = scattered.dir().normalize();
    let expected = Vec3::new(0.28734788, 0.0, 0.95782626);
    assert!(
        approx_eq(refracted, expected, 0.0001),
        "Refracted: expected {expected:?}, got {refracted:?}"
    );
}

#[test]
fn test_dielectric_total_internal_reflection() {
    let instance = Instance::sphere(Vec3::ZERO, 1.0, Default::default());

    let ray_origin = Vec3::new(0.0, 0.0, 0.5);
    let ray_dir = Vec3::new(1.0, 0.0, 0.0);
    let ray = Ray::new(ray_origin, ray_dir, 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit sphere from inside");

    assert!(!rec.front_face, "Should be exiting (front_face = false)");

    let expected_p = Vec3::new(0.8660254, 0.0, 0.5);
    let expected_norm = Vec3::new(-0.8660254, 0.0, -0.5);
    assert!(
        approx_eq(rec.p, expected_p, 0.0001),
        "Hit point: expected {:?}, got {:?}",
        expected_p,
        rec.p
    );
    assert!(
        approx_eq(rec.norm, expected_norm, 0.0001),
        "Normal: expected {:?}, got {:?}",
        expected_norm,
        rec.norm
    );

    let glass = Dielectric::new(1.5, 0.0);
    let solids = [SolidTexture::new(ScaledCurve::reflectance(Color::splat(
        0.5,
    )))];
    let tex_table = TextureTable { solids: &solids };
    let mut state = 12345u32;
    let mut scattered = Ray::default();
    let mut attenuation = Spectrum::default();

    glass.scatter(
        &mut state,
        &tex_table,
        &mut light(),
        &ray,
        &rec,
        &mut scattered,
        &mut attenuation,
    );

    let reflected = scattered.dir().normalize();
    let expected = Vec3::new(0.947822, 0.0, -0.31880012);
    assert!(
        approx_eq(reflected, expected, 0.0001),
        "TIR reflected: expected {expected:?}, got {reflected:?}"
    );
}

#[test]
fn test_dielectric_normal_incidence() {
    let instance = Instance::sphere(Vec3::ZERO, 1.0, Default::default());

    let ray = Ray::new(Vec3::new(0.0, 0.0, -2.0), Vec3::new(0.0, 0.0, 1.0), 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit sphere");

    let expected_p = Vec3::new(0.0, 0.0, -1.0);
    let expected_norm = Vec3::new(0.0, 0.0, -1.0);
    assert!(
        approx_eq(rec.p, expected_p, 0.0001),
        "Hit point: expected {:?}, got {:?}",
        expected_p,
        rec.p
    );
    assert!(
        approx_eq(rec.norm, expected_norm, 0.0001),
        "Normal: expected {:?}, got {:?}",
        expected_norm,
        rec.norm
    );

    let glass = Dielectric::new(1.5, 0.0);
    let solids = [SolidTexture::new(ScaledCurve::reflectance(Color::splat(
        0.5,
    )))];
    let tex_table = TextureTable { solids: &solids };
    let mut state = 12345u32;
    let mut scattered = Ray::default();
    let mut attenuation = Spectrum::default();

    glass.scatter(
        &mut state,
        &tex_table,
        &mut light(),
        &ray,
        &rec,
        &mut scattered,
        &mut attenuation,
    );

    let dir = scattered.dir().normalize();
    let expected = Vec3::new(0.0, 0.0, 1.0);
    assert!(
        approx_eq(dir, expected, 0.0001),
        "Normal incidence: expected {expected:?}, got {dir:?}"
    );
}

#[test]
fn test_lambertian_scatters_in_hemisphere() {
    let instance = Instance::sphere(Vec3::ZERO, 1.0, Default::default());

    let ray = Ray::new(Vec3::new(0.0, 0.0, -2.0), Vec3::new(0.0, 0.0, 1.0), 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit sphere");

    let expected_p = Vec3::new(0.0, 0.0, -1.0);
    let expected_norm = Vec3::new(0.0, 0.0, -1.0);
    assert!(
        approx_eq(rec.p, expected_p, 0.0001),
        "Hit point: expected {:?}, got {:?}",
        expected_p,
        rec.p
    );
    assert!(
        approx_eq(rec.norm, expected_norm, 0.0001),
        "Normal: expected {:?}, got {:?}",
        expected_norm,
        rec.norm
    );

    let lambertian = Lambertian::from_texture(TextureInfo::solid(0));
    let solids = [SolidTexture::new(ScaledCurve::reflectance(Color::splat(
        0.5,
    )))];
    let tex_table = TextureTable { solids: &solids };
    let mut state = rand::init_state();
    let mut scattered = Ray::default();
    let mut attenuation = Spectrum::default();

    lambertian.scatter(
        &mut state,
        &tex_table,
        &mut light(),
        &ray,
        &rec,
        &mut scattered,
        &mut attenuation,
    );

    let dir = scattered.dir().normalize();
    let expected = Vec3::new(0.81248367, 0.013498228, -0.5828276);
    assert!(
        approx_eq(dir, expected, 0.0001),
        "Lambertian scatter: expected {expected:?}, got {dir:?}"
    );
}

#[test]
fn test_lambertian_deterministic_with_seed() {
    let instance = Instance::sphere(Vec3::ZERO, 1.0, Default::default());

    let ray = Ray::new(Vec3::new(0.0, 0.0, -2.0), Vec3::new(0.0, 0.0, 1.0), 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit sphere");

    let lambertian = Lambertian::from_texture(TextureInfo::solid(0));
    let solids = [SolidTexture::new(ScaledCurve::reflectance(Color::splat(
        0.5,
    )))];
    let tex_table = TextureTable { solids: &solids };

    let mut state1 = 42u32;
    let mut scattered1 = Ray::default();
    let mut attenuation1 = Spectrum::default();

    lambertian.scatter(
        &mut state1,
        &tex_table,
        &mut light(),
        &ray,
        &rec,
        &mut scattered1,
        &mut attenuation1,
    );

    let mut state2 = 42u32;
    let mut scattered2 = Ray::default();
    let mut attenuation2 = Spectrum::default();

    lambertian.scatter(
        &mut state2,
        &tex_table,
        &mut light(),
        &ray,
        &rec,
        &mut scattered2,
        &mut attenuation2,
    );

    let dir1 = scattered1.dir().normalize();
    let dir2 = scattered2.dir().normalize();

    assert!(
        approx_eq(dir1, dir2, 0.0001),
        "Same seed should produce same result: {dir1:?} vs {dir2:?}"
    );

    let expected = Vec3::new(0.81248367, 0.013498228, -0.5828276);
    assert!(
        approx_eq(dir1, expected, 0.0001),
        "Lambertian with seed 42: expected {expected:?}, got {dir1:?}"
    );
}

#[test]
fn test_lambertian_grazing_angle() {
    let instance = Instance::sphere(Vec3::ZERO, 1.0, Default::default());

    let ray_origin = Vec3::new(0.0, 0.0, -2.0);
    let hit_point = Vec3::new(0.99, 0.0, -0.141);
    let ray_dir = (hit_point - ray_origin).normalize();
    let ray = Ray::new(ray_origin, ray_dir, 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit sphere");

    let expected_p = Vec3::new(0.66951627, 0.0, -0.74279743);
    let expected_norm = Vec3::new(0.66951627, 0.0, -0.74279743);
    assert!(
        approx_eq(rec.p, expected_p, 0.0001),
        "Hit point: expected {:?}, got {:?}",
        expected_p,
        rec.p
    );
    assert!(
        approx_eq(rec.norm, expected_norm, 0.0001),
        "Normal: expected {:?}, got {:?}",
        expected_norm,
        rec.norm
    );

    let lambertian = Lambertian::from_texture(TextureInfo::solid(0));
    let solids = [SolidTexture::new(ScaledCurve::reflectance(Color::splat(
        0.5,
    )))];
    let tex_table = TextureTable { solids: &solids };
    let mut state = rand::init_state();
    let mut scattered = Ray::default();
    let mut attenuation = Spectrum::default();

    lambertian.scatter(
        &mut state,
        &tex_table,
        &mut light(),
        &ray,
        &rec,
        &mut scattered,
        &mut attenuation,
    );

    let dir = scattered.dir().normalize();
    let expected = Vec3::new(0.96750796, 0.009416749, -0.252665);
    assert!(
        approx_eq(dir, expected, 0.0001),
        "Lambertian grazing: expected {expected:?}, got {dir:?}"
    );
}

#[test]
fn test_transformed_sphere_normals() {
    let instance = Instance::sphere(Vec3::new(5.0, 3.0, -10.0), 1.0, Default::default());

    let ray = Ray::new(Vec3::new(5.0, 3.0, -15.0), Vec3::new(0.0, 0.0, 1.0), 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit sphere");

    let expected_p = Vec3::new(5.0, 3.0, -11.0);
    let expected_norm = Vec3::new(0.0, 0.0, -1.0);
    assert!(
        approx_eq(rec.p, expected_p, 0.0001),
        "Hit point: expected {:?}, got {:?}",
        expected_p,
        rec.p
    );
    assert!(
        approx_eq(rec.norm, expected_norm, 0.0001),
        "Normal: expected {:?}, got {:?}",
        expected_norm,
        rec.norm
    );
}

#[test]
fn test_scaled_sphere_hit_and_normals() {
    let instance = Instance::sphere(Vec3::ZERO, 2.0, Default::default());

    let ray = Ray::new(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 0.0, 1.0), 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit scaled sphere");

    let expected_p = Vec3::new(0.0, 0.0, -2.0);
    let expected_norm = Vec3::new(0.0, 0.0, -1.0);
    assert!(
        approx_eq(rec.p, expected_p, 0.0001),
        "Hit point: expected {:?}, got {:?}",
        expected_p,
        rec.p
    );
    assert!(
        approx_eq(rec.norm, expected_norm, 0.0001),
        "Normal: expected {:?}, got {:?}",
        expected_norm,
        rec.norm
    );
}

#[test]
fn test_ray_from_inside_sphere() {
    let instance = Instance::sphere(Vec3::ZERO, 1.0, Default::default());

    let ray = Ray::new(Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0), 0.0);

    let rec = hit_instance(&instance, &ray).expect("Ray should hit sphere from inside");

    assert!(
        !rec.front_face,
        "front_face should be false when hitting from inside"
    );

    let expected_p = Vec3::new(0.0, 0.0, 1.0);
    let expected_norm = Vec3::new(0.0, 0.0, -1.0);
    assert!(
        approx_eq(rec.p, expected_p, 0.0001),
        "Hit point: expected {:?}, got {:?}",
        expected_p,
        rec.p
    );
    assert!(
        approx_eq(rec.norm, expected_norm, 0.0001),
        "Normal: expected {:?}, got {:?}",
        expected_norm,
        rec.norm
    );
}

#[test]
fn dispersion_bends_blue_more_than_red() {
    let flint = Dielectric::new(1.728, 0.0134);
    let ray = Ray::new(Vec3::new(-1.0, 0.0, 1.0), Vec3::new(1.0, 0.0, -1.0), 0.0);
    let rec = HitRecord {
        norm: Vec3::Z,
        front_face: true,
        ..Default::default()
    };
    let tex_table = TextureTable { solids: &[] };

    let bend = |micrometers: f32| {
        let mut wavelengths = light();
        wavelengths.micrometers.x = micrometers;

        (1..100)
            .find_map(|seed| {
                let mut state = seed * 7919;
                let mut scattered = Ray::default();
                let mut attenuation = Spectrum::default();
                flint.scatter(
                    &mut state,
                    &tex_table,
                    &mut wavelengths,
                    &ray,
                    &rec,
                    &mut scattered,
                    &mut attenuation,
                );

                (scattered.dir().z < 0.0).then(|| scattered.dir().normalize().x)
            })
            .expect("every ray was reflected")
    };

    let index = |micrometers: f32| FRAC_1_SQRT_2 / bend(micrometers);

    assert!((index(0.5876) - 1.728).abs() < 1e-3);
    assert!(index(0.45) > index(0.5876) + 0.02);
    assert!(index(0.65) < index(0.5876) - 0.005);
}

#[test]
fn a_path_is_split_only_once() {
    let mut wavelengths = light();

    assert_eq!(wavelengths.isolate(), Spectrum::new(4.0, 0.0, 0.0, 0.0));
    assert_eq!(wavelengths.isolate(), Spectrum::ONE);
}
