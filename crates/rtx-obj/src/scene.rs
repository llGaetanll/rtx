use rtx_mat::Hit;
use rtx_mat::HitRecord;
use rtx_prim::F;
use rtx_prim::KindSet;
use rtx_prim::Range;
use rtx_prim::Ray;

use crate::BvhNode;
use crate::Instance;
use crate::bvh;
use crate::hit_unit_quad;
use crate::hit_unit_sphere;
use crate::hit_unit_triangle;
use crate::primitive_kind;
use crate::transform_hit_to_world;
use crate::transform_ray_to_object;
use crate::unit_quad_surface;
use crate::unit_sphere_surface;
use crate::unit_triangle_surface;

const NONE: usize = u32::MAX as usize;

/// The surfaces of a scene and the hierarchy used to search them.
#[derive(Default)]
pub struct Scene<'a> {
    pub instances: &'a [Instance],

    /// The hierarchy over `instances`, as returned by `bvh::build`.
    pub nodes: &'a [BvhNode],

    primitives: KindSet,
}

impl<'a> Scene<'a> {
    pub fn new(instances: &'a [Instance], nodes: &'a [BvhNode]) -> Self {
        Self::specialized(instances, nodes, KindSet::ALL)
    }

    pub fn specialized(
        instances: &'a [Instance],
        nodes: &'a [BvhNode],
        primitives: KindSet,
    ) -> Self {
        Self {
            instances,
            nodes,
            primitives,
        }
    }

    fn hit_instance(&self, index: usize, ray: &Ray, t_int: &Range<F>, t: &mut F) -> bool {
        let inst = &self.instances[index];
        let ray = transform_ray_to_object(ray, &inst.inv_transform);

        if self.primitives.admits(primitive_kind::SPHERE, inst.kind) {
            hit_unit_sphere(&ray, t_int, t)
        } else if self.primitives.admits(primitive_kind::QUAD, inst.kind) {
            hit_unit_quad(&ray, t_int, t)
        } else if self.primitives.admits(primitive_kind::TRIANGLE, inst.kind) {
            hit_unit_triangle(&ray, t_int, t)
        } else {
            false
        }
    }

    fn surface(&self, index: usize, ray: &Ray, t: F, rec: &mut HitRecord) {
        let inst = &self.instances[index];
        let p = transform_ray_to_object(ray, &inst.inv_transform).at(t);

        if self.primitives.admits(primitive_kind::SPHERE, inst.kind) {
            unit_sphere_surface(p, rec);
        } else if self.primitives.admits(primitive_kind::QUAD, inst.kind) {
            unit_quad_surface(p, rec);
        } else if self.primitives.admits(primitive_kind::TRIANGLE, inst.kind) {
            unit_triangle_surface(p, rec);
        }

        rec.t = t;
        rec.mat = inst.material;
        rec.light_index = inst.light_index;
        transform_hit_to_world(rec, &inst.inv_transform, ray);
    }

    /// Whether anything lies along the ray within `range`. Cheaper than `hit`, since it
    /// stops at the first thing found.
    pub fn occluded(&self, ray: &Ray, range: &Range<F>) -> bool {
        let inv_dir = bvh::inv_dir(ray.dir());
        let orig = ray.orig();

        let mut node = 0;
        while node < self.nodes.len() {
            let current = &self.nodes[node];

            if !bvh::node_hit(current, orig, inv_dir, range.start, range.end) {
                node = current.exit as usize;
                continue;
            }

            for i in 0..current.count as usize {
                let index = current.first as usize + i;

                if self.hit_instance(index, ray, range, &mut 0.) {
                    return true;
                }
            }

            node += 1;
        }

        false
    }
}

impl Hit for Scene<'_> {
    fn hit(&self, ray: &Ray, t_int: &mut Range<F>, rec: &mut HitRecord) -> bool {
        let mut nearest = NONE;
        let mut closest = t_int.end;

        let inv_dir = bvh::inv_dir(ray.dir());
        let orig = ray.orig();

        let mut node = 0;
        while node < self.nodes.len() {
            let current = &self.nodes[node];

            if !bvh::node_hit(current, orig, inv_dir, t_int.start, closest) {
                node = current.exit as usize;
                continue;
            }

            for i in 0..current.count as usize {
                let index = current.first as usize + i;
                let range = Range::new(t_int.start, closest);

                if self.hit_instance(index, ray, &range, &mut closest) {
                    nearest = index;
                }
            }

            node += 1;
        }

        if nearest == NONE {
            return false;
        }

        self.surface(nearest, ray, closest, rec);

        true
    }
}
