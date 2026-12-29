use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_mat::HitRecord;
use rtx_mat::MaterialInfo;
use rtx_prim::Aabb;
use rtx_prim::F;
use rtx_prim::Mat4;
use rtx_prim::PI;
use rtx_prim::Point3;
use rtx_prim::Range;
use rtx_prim::Ray;
use rtx_prim::Vec3;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;

/// The values of `Instance::kind`. Integers rather than an enum because every bit
/// pattern of an uploaded type has to be valid.
pub mod primitive_kind {
    pub const SPHERE: u32 = 0;
    pub const QUAD: u32 = 1;
    pub const TRIANGLE: u32 = 2;
    pub const CUBE: u32 = 3;
}

/// A unit primitive placed in the world by a transform.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Instance {
    /// Maps world space to the primitive's own space.
    pub inv_transform: Mat4,

    /// The material of the surface, or of the medium inside it.
    pub material: MaterialInfo,

    /// Which primitive this is, from `primitive_kind`.
    pub kind: u32,

    /// Index of this surface in the light buffer, or `NOT_A_LIGHT`.
    pub light_index: u32,
}

// SAFETY: `repr(C)` over floats and integers, with every bit pattern valid. The size
// assertion below rules out padding.
unsafe impl Zeroable for Instance {}
unsafe impl Pod for Instance {}

const _: () = assert!(core::mem::size_of::<Mat4>() == 64);
const _: () = assert!(core::mem::size_of::<Instance>() == 80);

impl Default for Instance {
    fn default() -> Self {
        Self {
            inv_transform: Mat4::IDENTITY,
            material: MaterialInfo::default(),
            kind: primitive_kind::SPHERE,
            light_index: crate::NOT_A_LIGHT,
        }
    }
}

impl Instance {
    /// An instance of the primitive `kind`, moved into the world by `transform`.
    pub fn new(kind: u32, transform: Mat4, material: MaterialInfo) -> Self {
        Self {
            inv_transform: transform.inverse(),
            material,
            kind,
            light_index: crate::NOT_A_LIGHT,
        }
    }

    /// A sphere with the given center and radius.
    pub fn sphere(center: Point3, radius: F, material: MaterialInfo) -> Self {
        let transform = Mat4::from_translation(center) * Mat4::from_scale(Vec3::splat(radius));
        Self::new(primitive_kind::SPHERE, transform, material)
    }

    /// A solid box between the corners `min` and `max`, with `xform` applied on top.
    /// `max` must be greater than `min` on every axis.
    pub fn cube(min: Point3, max: Point3, xform: Mat4, material: MaterialInfo) -> Self {
        let transform = xform * Mat4::from_translation(min) * Mat4::from_scale(max - min);
        Self::new(primitive_kind::CUBE, transform, material)
    }

    /// A box in world space containing the instance. It bounds the transformed corners
    /// of the unit primitive, so it can be larger than a rotated sphere needs.
    pub fn world_bbox(&self) -> Aabb {
        let transform = self.inv_transform.inverse();

        let (lo, hi) = match self.kind {
            primitive_kind::SPHERE => (Vec3::splat(-1.), Vec3::ONE),
            primitive_kind::CUBE => (Vec3::ZERO, Vec3::ONE),
            _ => (Vec3::ZERO, Vec3::new(1., 1., 0.)),
        };

        let mut min = Vec3::splat(F::INFINITY);
        let mut max = Vec3::splat(F::NEG_INFINITY);

        for corner in 0..8 {
            if self.kind == primitive_kind::TRIANGLE && corner & 3 == 3 {
                continue;
            }

            let p = transform.transform_point3(Vec3::new(
                if corner & 1 == 0 { lo.x } else { hi.x },
                if corner & 2 == 0 { lo.y } else { hi.y },
                if corner & 4 == 0 { lo.z } else { hi.z },
            ));

            min = min.min(p);
            max = max.max(p);
        }

        Aabb::from_points(min, max)
    }

    /// A parallelogram with a corner at `q` and edges `u` and `v`. Its front faces along
    /// `u` cross `v`.
    pub fn quad(q: Point3, u: Vec3, v: Vec3, material: MaterialInfo) -> Self {
        Self::quad_transformed(Mat4::IDENTITY, q, u, v, material)
    }

    /// A parallelogram as built by `quad`, with `xform` applied on top.
    pub fn quad_transformed(
        xform: Mat4,
        q: Point3,
        u: Vec3,
        v: Vec3,
        material: MaterialInfo,
    ) -> Self {
        let normal = u.cross(v).normalize();
        let basis = Mat4::from_cols(
            u.extend(0.0),
            v.extend(0.0),
            normal.extend(0.0),
            q.extend(1.0),
        );
        Self::new(primitive_kind::QUAD, xform * basis, material)
    }

    /// A triangle whose front is the side that sees `a`, `b` and `c` in
    /// counterclockwise order.
    pub fn triangle(a: Point3, b: Point3, c: Point3, material: MaterialInfo) -> Self {
        let ab = b - a;
        let ac = c - a;
        let normal = ab.cross(ac).normalize();

        let transform = Mat4::from_cols(
            ab.extend(0.0),
            ac.extend(0.0),
            normal.extend(0.0),
            a.extend(1.0),
        );

        Self::new(primitive_kind::TRIANGLE, transform, material)
    }
}

/// The six outward facing sides of the box between corners `a` and `b`, after
/// applying `xform`. Each is a corner and the two edges leading away from it.
pub fn box_quads(a: Point3, b: Point3, xform: Mat4) -> [(Point3, Vec3, Vec3); 6] {
    let min = a.min(b);
    let max = a.max(b);

    let dx = Vec3::new(max.x - min.x, 0., 0.);
    let dy = Vec3::new(0., max.y - min.y, 0.);
    let dz = Vec3::new(0., 0., max.z - min.z);

    let face = |q: Point3, u: Vec3, v: Vec3| {
        (
            xform.transform_point3(q),
            xform.transform_vector3(u),
            xform.transform_vector3(v),
        )
    };

    // Spelled out because rust-gpu cannot compile `array::map`.
    [
        face(Point3::new(min.x, min.y, max.z), dx, dy),
        face(Point3::new(max.x, min.y, max.z), -dz, dy),
        face(Point3::new(max.x, min.y, min.z), -dx, dy),
        face(Point3::new(min.x, min.y, min.z), dz, dy),
        face(Point3::new(min.x, max.y, max.z), dx, -dz),
        face(Point3::new(min.x, min.y, min.z), dx, dz),
    ]
}

/// Whether a ray hits the unit sphere at the origin within `t_int`. On a hit, `t` is
/// set to the nearest one, and otherwise it is left alone.
pub fn hit_unit_sphere(ray: &Ray, t_int: &Range<F>, t: &mut F) -> bool {
    let oc: Vec3 = -ray.orig();

    let a = ray.dir().length_squared();
    let h = ray.dir().dot(oc);
    let c = oc.length_squared() - 1.0;

    let disc = h * h - a * c;
    if disc < 0.0 {
        return false;
    }

    let sqrtd = disc.sqrt();

    let mut root = (h - sqrtd) / a;
    if !t_int.contains(&root) {
        root = (h + sqrtd) / a;
        if !t_int.contains(&root) {
            return false;
        }
    }

    *t = root;

    true
}

/// Fill in the outward normal and surface coordinates, in object space, at a point on
/// the unit sphere. `u` runs around the Y axis and `v` from the bottom to the top.
pub fn unit_sphere_surface(p: Point3, rec: &mut HitRecord) {
    let theta = (-p.y).acos();
    let phi = (-p.z).atan2(p.x) + PI;

    rec.u = phi / (2.0 * PI);
    rec.v = theta / PI;
    rec.norm = p;
}

/// Whether a ray hits the unit square in the XY plane, with corners at the origin and
/// (1, 1, 0), within `t_int`. `t` is set on a hit and otherwise left alone.
pub fn hit_unit_quad(ray: &Ray, t_int: &Range<F>, t: &mut F) -> bool {
    const EPSILON: F = 1e-8;

    if ray.dir().z.abs() < EPSILON {
        return false;
    }

    let plane_t = -ray.orig().z / ray.dir().z;
    if !t_int.contains(&plane_t) {
        return false;
    }

    let p = ray.at(plane_t);

    // rust-gpu cannot compile `RangeInclusive::contains`.
    #[allow(clippy::manual_range_contains)]
    if p.x < 0.0 || p.x > 1.0 || p.y < 0.0 || p.y > 1.0 {
        return false;
    }

    *t = plane_t;

    true
}

/// Fill in the normal and surface coordinates, in object space, at a point on the unit
/// square.
pub fn unit_quad_surface(p: Point3, rec: &mut HitRecord) {
    rec.u = p.x;
    rec.v = p.y;
    rec.norm = Vec3::Z;
}

/// Whether a ray hits the triangle with vertices at the origin, (1, 0, 0) and (0, 1, 0)
/// within `t_int`. `t` is set on a hit and otherwise left alone.
pub fn hit_unit_triangle(ray: &Ray, t_int: &Range<F>, t: &mut F) -> bool {
    const EPSILON: F = 1e-8;

    if ray.dir().z.abs() < EPSILON {
        return false;
    }

    let plane_t = -ray.orig().z / ray.dir().z;
    if !t_int.contains(&plane_t) {
        return false;
    }

    let p = ray.at(plane_t);
    if p.x < 0.0 || p.y < 0.0 || p.x + p.y > 1.0 {
        return false;
    }

    *t = plane_t;

    true
}

/// Fill in the normal and surface coordinates, in object space, at a point on the unit
/// triangle. `u` and `v` are the weights of its second and third vertices.
pub fn unit_triangle_surface(p: Point3, rec: &mut HitRecord) {
    rec.u = p.x;
    rec.v = p.y;
    rec.norm = Vec3::Z;
}

/// Whether a ray hits a side of the cube between the origin and (1, 1, 1) within
/// `t_int`. On a hit, `t` is set to the nearest one, and otherwise it is left alone.
pub fn hit_unit_cube(ray: &Ray, t_int: &Range<F>, t: &mut F) -> bool {
    let mut crossing = Range::default();
    if !cross_unit_cube(ray, &mut crossing) {
        return false;
    }

    if t_int.contains(&crossing.start) {
        *t = crossing.start;
    } else if t_int.contains(&crossing.end) {
        *t = crossing.end;
    } else {
        return false;
    }

    true
}

/// Fill in the outward normal and surface coordinates, in object space, at a point on
/// the unit cube. The coordinates span each side separately.
pub fn unit_cube_surface(p: Point3, rec: &mut HitRecord) {
    let from_center = p - Vec3::splat(0.5);
    let distance = from_center.abs();

    if distance.x >= distance.y && distance.x >= distance.z {
        rec.norm = Vec3::X * from_center.x.signum();
        rec.u = p.z;
        rec.v = p.y;
    } else if distance.y >= distance.z {
        rec.norm = Vec3::Y * from_center.y.signum();
        rec.u = p.x;
        rec.v = p.z;
    } else {
        rec.norm = Vec3::Z * from_center.z.signum();
        rec.u = p.x;
        rec.v = p.y;
    }
}

/// Whether the line along a ray passes through the unit cube. If so, `crossing` is
/// where it enters and leaves, either of which can be behind the ray's origin. If not,
/// the contents of `crossing` are meaningless.
pub fn cross_unit_cube(ray: &Ray, crossing: &mut Range<F>) -> bool {
    let inv_dir = Vec3::ONE / ray.dir();
    let t0 = -ray.orig() * inv_dir;
    let t1 = (Vec3::ONE - ray.orig()) * inv_dir;

    crossing.start = t0.min(t1).max_element();
    crossing.end = t0.max(t1).min_element();

    crossing.start < crossing.end
}

/// Whether the line along a ray passes through the unit sphere, with `crossing` as in
/// `cross_unit_cube`.
pub fn cross_unit_sphere(ray: &Ray, crossing: &mut Range<F>) -> bool {
    let oc = -ray.orig();

    let a = ray.dir().length_squared();
    let h = ray.dir().dot(oc);
    let c = oc.length_squared() - 1.0;

    let disc = h * h - a * c;
    if disc <= 0.0 {
        return false;
    }

    let sqrtd = disc.sqrt();
    crossing.start = (h - sqrtd) / a;
    crossing.end = (h + sqrtd) / a;

    true
}

/// A world space ray in object space. Its direction is not normalized, so `t` means
/// the same along both.
pub fn transform_ray_to_object(ray: &Ray, inv_transform: &Mat4) -> Ray {
    let orig = (*inv_transform * ray.orig().extend(1.0)).truncate();
    let dir = (*inv_transform * ray.dir().extend(0.0)).truncate();
    Ray::new(orig, dir, ray.time())
}

/// Convert a hit found in object space to world space.
pub fn transform_hit_to_world(rec: &mut HitRecord, inv_transform: &Mat4, world_ray: &Ray) {
    rec.p = world_ray.at(rec.t);

    let world_normal = (inv_transform.transpose() * rec.norm.extend(0.0))
        .truncate()
        .normalize();

    rec.set_norm(world_ray, world_normal);
}
