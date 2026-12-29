use rtx_mat::MaterialInfo;
use rtx_obj::Instance;
use rtx_obj::PrimitiveSet;
use rtx_obj::primitive_kind;
use rtx_prim::Point3;
use rtx_prim::Vec3;

const KINDS: [u32; 3] = [
    primitive_kind::SPHERE,
    primitive_kind::QUAD,
    primitive_kind::TRIANGLE,
];

fn instance(kind: u32) -> Instance {
    let material = MaterialInfo::lambertian(0);

    match kind {
        primitive_kind::SPHERE => Instance::sphere(Point3::ZERO, 1.0, material),
        primitive_kind::QUAD => Instance::quad(Point3::ZERO, Vec3::X, Vec3::Y, material),
        _ => Instance::triangle(Point3::ZERO, Vec3::X, Vec3::Y, material),
    }
}

#[test]
fn every_set_admits_exactly_the_kind_of_each_instance_in_it() {
    for bits in 1..8u32 {
        let present: Vec<u32> = KINDS.into_iter().filter(|k| bits & 1 << k != 0).collect();
        let instances: Vec<Instance> = present.iter().map(|&k| instance(k)).collect();
        let set = PrimitiveSet::of(&instances);

        assert_eq!(set.bits(), bits);

        for &actual in &present {
            let admitted: Vec<u32> = KINDS
                .into_iter()
                .filter(|&k| set.admits(k, actual))
                .collect();
            assert_eq!(admitted, [actual], "set {bits:#b}");
        }
    }
}
