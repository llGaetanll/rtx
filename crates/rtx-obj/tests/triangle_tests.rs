use rtx_mat::Hit;
use rtx_mat::HitRecord;
use rtx_mat::MaterialInfo;
use rtx_obj::Instance;
use rtx_obj::Light;
use rtx_obj::Lights;
use rtx_obj::Scene;
use rtx_obj::bvh;
use rtx_prim::F;
use rtx_prim::Point3;
use rtx_prim::RandState;
use rtx_prim::Range;
use rtx_prim::Ray;
use rtx_prim::Vec3;
use rtx_prim::rand;

const A: Point3 = Point3::new(1.0, -1.0, 2.0);
const B: Point3 = Point3::new(4.0, 0.5, 1.0);
const C: Point3 = Point3::new(0.0, 3.0, 3.0);

fn material() -> MaterialInfo {
    MaterialInfo::diffuse_light(0)
}

fn trace(mut instances: Vec<Instance>, ray: &Ray) -> Option<HitRecord> {
    let nodes = bvh::build(&mut instances);
    let mut rec = HitRecord::default();

    Scene::new(&instances, &nodes)
        .hit(&mut 1, ray, &mut Range::new(0.001, F::MAX), &mut rec)
        .then_some(rec)
}

fn aimed_at(u: F, v: F, side: F) -> Ray {
    let normal = (B - A).cross(C - A).normalize();
    let target = A + u * (B - A) + v * (C - A);

    Ray::new(target + side * 5.0 * normal, -side * normal, 0.0)
}

#[test]
fn a_triangle_is_hit_only_inside_its_edges() {
    let triangle = || vec![Instance::triangle(A, B, C, material())];

    for (u, v) in [(0.3, 0.3), (0.01, 0.01), (0.98, 0.01), (0.01, 0.98)] {
        let rec = trace(triangle(), &aimed_at(u, v, 1.0)).expect("missed the triangle");

        assert!((rec.t - 5.0).abs() < 1e-4);
        assert!((rec.u - u).abs() < 1e-4);
        assert!((rec.v - v).abs() < 1e-4);
    }

    for (u, v) in [(0.51, 0.51), (0.9, 0.9), (-0.01, 0.5), (0.5, -0.01)] {
        assert!(trace(triangle(), &aimed_at(u, v, 1.0)).is_none());
    }
}

#[test]
fn winding_decides_the_front_face() {
    let front = aimed_at(0.3, 0.3, 1.0);
    let back = aimed_at(0.3, 0.3, -1.0);
    let hit = |a, b, c, ray| trace(vec![Instance::triangle(a, b, c, material())], ray).unwrap();

    assert!(hit(A, B, C, &front).front_face);
    assert!(!hit(A, B, C, &back).front_face);
    assert!(!hit(A, C, B, &front).front_face);
}

#[test]
fn two_triangles_match_the_quad_they_divide() {
    let (u, v) = (B - A, C - A);
    let d = A + u + v;

    let quad = || vec![Instance::quad(A, u, v, material())];
    let triangles = || {
        vec![
            Instance::triangle(A, B, C, material()),
            Instance::triangle(d, C, B, material()),
        ]
    };

    let mut state: RandState = 4321;
    let mut hits = 0;

    for _ in 0..2000 {
        let ray = aimed_at(
            rand::rand_f_range(&mut state, Range::new(-0.5, 1.5)),
            rand::rand_f_range(&mut state, Range::new(-0.5, 1.5)),
            1.0,
        );

        match (trace(quad(), &ray), trace(triangles(), &ray)) {
            (Some(q), Some(t)) => {
                assert!((q.t - t.t).abs() < 1e-4);
                assert!(q.norm.distance(t.norm) < 1e-4);
                hits += 1;
            }
            (None, None) => {}
            (q, t) => panic!("quad hit: {}, triangles hit: {}", q.is_some(), t.is_some()),
        }
    }

    assert!(hits > 200);
}

#[test]
fn the_bounding_box_is_no_larger_than_the_triangle() {
    let bbox = Instance::triangle(A, B, C, material()).world_bbox();

    for axis in 0..3 {
        let lo = A[axis].min(B[axis]).min(C[axis]);
        let hi = A[axis].max(B[axis]).max(C[axis]);

        assert!((bbox[axis].start - lo).abs() < 1e-3);
        assert!((bbox[axis].end - hi).abs() < 1e-3);
    }
}

#[test]
fn light_samples_cover_the_triangle_uniformly() {
    let lights = [Light::triangle(A, B, C, material())];
    let lights = Lights::new(&lights);
    let area = (B - A).cross(C - A).length() / 2.0;
    let normal = (B - A).cross(C - A).normalize();
    let from = A + 5.0 * normal;

    let samples = 100_000;
    let mut state: RandState = 77;
    let mut mean = Vec3::ZERO;

    for _ in 0..samples {
        let sample = lights.sample(&mut state, from);

        assert!(sample.u >= 0.0 && sample.v >= 0.0 && sample.u + sample.v <= 1.0);

        let cos = normal.dot(-sample.dir);
        let expected = sample.dist * sample.dist / (cos * area);
        assert!((sample.pdf - expected).abs() < expected * 1e-4);

        mean += (from + sample.dir * sample.dist) / samples as F;
    }

    assert!(mean.distance((A + B + C) / 3.0) < 0.02);
}
