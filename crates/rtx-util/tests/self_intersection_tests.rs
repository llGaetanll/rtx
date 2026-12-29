use rtx_mat::Hit;
use rtx_mat::HitRecord;
use rtx_mat::MaterialInfo;
use rtx_obj::Instance;
use rtx_obj::Scene;
use rtx_prim::F;
use rtx_prim::Point3;
use rtx_prim::Range;
use rtx_prim::Ray;
use rtx_prim::Vec3;
use rtx_util::ray_epsilon;
use rtx_util::ray_epsilon_at;

const TILT: F = 0.261_799_4;

fn hemisphere(norm: Vec3, count: usize) -> Vec<Vec3> {
    let (u, v) = norm.any_orthonormal_pair();

    (0..count)
        .map(|i| {
            let t = (i as F + 0.5) / count as F;
            let cos_theta = t;
            let sin_theta = (1.0 - cos_theta * cos_theta).sqrt();
            let phi = i as F * 2.399_963_2;

            (u * (sin_theta * phi.cos()) + v * (sin_theta * phi.sin()) + norm * cos_theta)
                .normalize()
        })
        .collect()
}

fn wall_at(dist: F) -> Vec<Instance> {
    let (c, s) = (TILT.cos(), TILT.sin());

    vec![Instance::quad(
        Point3::new(0.0, 0.0, dist),
        Vec3::new(555.0 * c, 0.0, 555.0 * s),
        Vec3::new(0.0, 555.0, 0.0),
        MaterialInfo::default(),
    )]
}

fn self_hits(dist: F, grid: usize, dirs: usize) -> (usize, usize) {
    let mut instances = wall_at(dist);
    let bvh = rtx_obj::bvh::build(&mut instances);
    let world = Scene::new(&instances, &bvh);

    let (c, s) = (TILT.cos(), TILT.sin());
    let edge_u = Vec3::new(555.0 * c, 0.0, 555.0 * s);
    let edge_v = Vec3::new(0.0, 555.0, 0.0);
    let corner = Point3::new(0.0, 0.0, dist);

    let mut hits = 0;
    let mut total = 0;

    for gy in 0..grid {
        for gx in 0..grid {
            let u = (gx as F + 0.317) / grid as F;
            let v = (gy as F + 0.673) / grid as F;
            let aim = corner + edge_u * u + edge_v * v;

            let eye = Point3::new(277.5, 392.9, dist - 1079.46);
            let camera = Ray::new(eye, aim - eye, 0.0);
            let mut first = HitRecord::default();
            let mut reach = Range::new(ray_epsilon(&camera), F::MAX);
            assert!(
                world.hit(&mut 1, &camera, &mut reach, &mut first),
                "the camera ray missed the wall it was aimed at"
            );
            let (p, norm) = (first.p, first.norm);
            let travelled = first.t * camera.dir().length();

            for &dir in &hemisphere(norm, dirs) {
                let ray = Ray::new(p, dir, 0.0);
                let mut range = Range::new(ray_epsilon_at(p, 1.0, travelled), F::MAX);
                let mut rec = HitRecord::default();

                total += 1;
                if world.hit(&mut 1, &ray, &mut range, &mut rec) {
                    hits += 1;
                }
            }
        }
    }

    (hits, total)
}

#[test]
fn a_ray_leaving_a_quad_never_finds_it_again() {
    for dist in [1.0, 10.0, 100.0, 555.0, 1400.0, 10_000.0] {
        let (hits, total) = self_hits(dist, 8, 64);

        assert_eq!(
            hits, 0,
            "a quad {dist} from the origin caught {hits} of the {total} rays leaving it"
        );
    }
}

#[test]
fn the_offset_is_a_distance_and_not_a_count_of_direction_lengths() {
    let orig = Point3::new(300.0, 400.0, 500.0);
    let dir = Vec3::new(0.0, 0.0, 1.0);

    for scale in [1.0, 0.001, 7.5, 1079.46] {
        let ray = Ray::new(orig, dir * scale, 0.0);

        let reach = ray_epsilon(&ray) * ray.dir().length();
        let unit = ray_epsilon(&Ray::new(orig, dir, 0.0));

        assert!(
            (reach - unit).abs() <= unit * 1e-3,
            "a direction {scale} long moved the cutoff from {unit} to {reach}"
        );
    }
}

#[test]
fn the_offset_stays_between_the_rounding_and_anything_visible() {
    for dist in [1.0, 555.0, 1400.0, 10_000.0] {
        let orig = Point3::new(dist, dist * 0.5, dist * 0.25);
        let ray = Ray::new(orig, Vec3::new(0.0, 0.0, 1.0), 0.0);
        let offset = ray_epsilon(&ray) * ray.dir().length();

        let rounding = dist * F::EPSILON;

        assert!(
            offset >= rounding * 16.0,
            "at {dist} out the offset is {offset}, too close to the {rounding} the \
             coordinate is rounded by"
        );

        assert!(
            offset <= (dist * 1e-3).max(1e-3),
            "at {dist} out the offset is {offset}, large enough to show"
        );
    }
}
