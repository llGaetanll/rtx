use rtx_mat::MaterialInfo;
use rtx_obj::Light;
use rtx_obj::Lights;
use rtx_obj::light_kind;
use rtx_prim::Point3;
use rtx_prim::RandState;
use rtx_prim::Vec3;

fn cornell_light() -> Light {
    Light::quad(
        Point3::new(343.0, 784.7828, 332.0),
        Vec3::new(-130.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, -105.0),
        MaterialInfo::diffuse_light(0),
    )
}

fn unit_quad() -> Light {
    Light::quad(
        Point3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        MaterialInfo::diffuse_light(0),
    )
}

#[test]
fn quad_light_records_its_area_and_facing() {
    let light = cornell_light();

    assert_eq!(light.kind, light_kind::QUAD);
    assert_eq!(light.area, 130.0 * 105.0);

    assert_eq!(light.norm(), Vec3::new(0.0, -1.0, 0.0));

    let material = light.material();
    assert_eq!(material.kind, MaterialInfo::diffuse_light(0).kind);
    assert_eq!(material.index, 0);
}

fn triangle_solid_angle(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    let (la, lb, lc) = (a.length() as f64, b.length() as f64, c.length() as f64);

    let numerator = a.dot(b.cross(c)) as f64;
    let denominator =
        la * lb * lc + a.dot(b) as f64 * lc + a.dot(c) as f64 * lb + b.dot(c) as f64 * la;

    2.0 * numerator.atan2(denominator)
}

fn quad_solid_angle(light: &Light, from: Point3) -> f64 {
    let q = Vec3::new(light.q[0], light.q[1], light.q[2]) - from;
    let u = Vec3::new(light.u[0], light.u[1], light.u[2]);
    let v = Vec3::new(light.v[0], light.v[1], light.v[2]);

    (triangle_solid_angle(q, q + u, q + u + v) + triangle_solid_angle(q, q + u + v, q + v)).abs()
}

#[test]
fn quad_pdf_matches_the_solid_angle_the_light_subtends() {
    let light = cornell_light();
    let lights = [light];
    let lights = Lights::new(&lights);

    let viewpoints = [
        Point3::new(277.5, 100.0, 277.5),
        Point3::new(100.0, 300.0, 200.0),
        Point3::new(500.0, 50.0, 500.0),
    ];

    for (i, from) in viewpoints.iter().enumerate() {
        let mut state: RandState = 0x9e3779b9u32.wrapping_add((i as u32).wrapping_mul(2654435761));

        let samples = 400_000;
        let mut total = 0.0f64;

        for _ in 0..samples {
            let sample = lights.sample(&mut state, *from);
            assert!(sample.pdf > 0.0, "the panel is fully visible from {from:?}");

            total += 1.0 / sample.pdf as f64;
        }

        let estimated = total / samples as f64;
        let analytic = quad_solid_angle(&light, *from);

        assert!(
            (estimated - analytic).abs() < analytic * 2e-3,
            "from {from:?} the sampler implies a solid angle of {estimated}, \
             but the panel subtends {analytic}"
        );
    }
}

#[test]
fn pdf_agrees_with_the_density_sample_produced() {
    let lights = [cornell_light()];
    let lights = Lights::new(&lights);

    let from = Point3::new(277.5, 200.0, 277.5);
    let mut state: RandState = 12345;

    for _ in 0..10_000 {
        let sample = lights.sample(&mut state, from);

        let recovered = lights.pdf(sample.index, from, sample.dir, sample.dist);

        assert!(
            (recovered - sample.pdf).abs() <= sample.pdf * 1e-5,
            "pdf() said {recovered}, sample said {}",
            sample.pdf
        );
    }
}

#[test]
fn selection_probability_is_included_once() {
    let one = [unit_quad()];
    let four = [unit_quad(), unit_quad(), unit_quad(), unit_quad()];

    let from = Point3::new(0.5, 0.5, 2.0);

    let single = Lights::new(&one).pdf(0, from, Vec3::new(0.0, 0.0, -1.0), 2.0);
    let quadruple = Lights::new(&four).pdf(2, from, Vec3::new(0.0, 0.0, -1.0), 2.0);

    assert!((single - 4.0 * quadruple).abs() < 1e-6);

    let mut state: RandState = 7;
    let sampled = Lights::new(&four).sample(&mut state, from);
    let direct = Lights::new(&one).pdf(0, from, sampled.dir, sampled.dist);

    assert!((direct - 4.0 * sampled.pdf).abs() < direct * 1e-5);
}

#[test]
fn a_point_behind_the_light_gets_no_sample() {
    let lights = [unit_quad()];
    let lights = Lights::new(&lights);

    let mut state: RandState = 99;

    let behind = Point3::new(0.5, 0.5, -2.0);

    for _ in 0..1000 {
        assert_eq!(lights.sample(&mut state, behind).pdf, 0.0);
    }

    let edge_on = Vec3::new(1.0, 0.0, 0.0);
    assert_eq!(lights.pdf(0, behind, edge_on, 2.0), 0.0);
}

#[test]
fn an_empty_light_list_samples_to_nothing() {
    let lights = Lights::new(&[]);
    let mut state: RandState = 1;

    assert!(lights.is_empty());
    assert_eq!(lights.sample(&mut state, Point3::ZERO).pdf, 0.0);
    assert_eq!(lights.pdf(0, Point3::ZERO, Vec3::Z, 1.0), 0.0);
}

#[test]
fn sphere_samples_land_on_the_side_of_the_sphere_that_is_seen() {
    let center = Point3::new(3.0, 8.0, -2.0);

    for radius in [0.05, 0.5, 4.0] {
        let light = [Light::sphere(
            center,
            radius,
            MaterialInfo::diffuse_light(0),
        )];
        let lights = Lights::new(&light);

        for from in [Point3::ZERO, Point3::new(20.0, 8.0, -2.0)] {
            let mut state: RandState = 4242;

            let sin = radius as f64 / (center - from).length() as f64;
            let solid_angle = 2.0 * std::f64::consts::PI * (1.0 - (1.0 - sin * sin).sqrt());

            for _ in 0..10_000 {
                let sample = lights.sample(&mut state, from);
                let on_light = from + sample.dir * sample.dist;
                let norm = (on_light - center) / radius;

                assert!((norm.length() - 1.0).abs() < 1e-3, "off by {norm:?}");
                assert!(norm.dot(-sample.dir) > -1e-2, "on the far side");
                assert!((sample.pdf as f64 * solid_angle - 1.0).abs() < 1e-4);
                assert_eq!(
                    lights.pdf(0, from, sample.dir, sample.dist),
                    sample.pdf,
                    "pdf() and sample() disagree"
                );
            }
        }
    }
}

#[test]
fn a_point_inside_a_sphere_light_gets_no_sample() {
    let light = [Light::sphere(
        Point3::ZERO,
        2.0,
        MaterialInfo::diffuse_light(0),
    )];
    let lights = Lights::new(&light);
    let mut state: RandState = 5;

    for from in [Point3::ZERO, Point3::new(1.0, 0.5, 0.0)] {
        assert_eq!(lights.sample(&mut state, from).pdf, 0.0);
        assert_eq!(lights.pdf(0, from, Vec3::X, 1.0), 0.0);
    }
}
