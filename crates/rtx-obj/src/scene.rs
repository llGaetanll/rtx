use rtx_mat::Hit;
use rtx_mat::HitRecord;
use rtx_prim::F;
use rtx_prim::Range;
use rtx_prim::Ray;

use crate::BvhNode;
use crate::Instance;
use crate::PrimitiveSet;
use crate::bvh;
use crate::hit_unit_quad;
use crate::hit_unit_sphere;
use crate::hit_unit_triangle;
use crate::primitive_kind;
use crate::transform_hit_to_world;
use crate::transform_ray_to_object;

/// The surfaces of a scene and the hierarchy used to search them.
#[derive(Default)]
pub struct Scene<'a> {
    pub instances: &'a [Instance],

    /// The hierarchy over `instances`, as returned by `bvh::build`.
    pub nodes: &'a [BvhNode],

    primitives: PrimitiveSet,
}

impl<'a> Scene<'a> {
    pub fn new(instances: &'a [Instance], nodes: &'a [BvhNode]) -> Self {
        Self::specialized(instances, nodes, PrimitiveSet::ALL)
    }

    pub fn specialized(
        instances: &'a [Instance],
        nodes: &'a [BvhNode],
        primitives: PrimitiveSet,
    ) -> Self {
        Self {
            instances,
            nodes,
            primitives,
        }
    }

    fn hit_primitive(
        &self,
        kind: u32,
        ray: &Ray,
        t_int: &mut Range<F>,
        rec: &mut HitRecord,
    ) -> bool {
        if self.primitives.admits(primitive_kind::SPHERE, kind) {
            hit_unit_sphere(ray, t_int, rec)
        } else if self.primitives.admits(primitive_kind::QUAD, kind) {
            hit_unit_quad(ray, t_int, rec)
        } else if self.primitives.admits(primitive_kind::TRIANGLE, kind) {
            hit_unit_triangle(ray, t_int, rec)
        } else {
            false
        }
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
                let inst = &self.instances[current.first as usize + i];

                let obj_ray = transform_ray_to_object(ray, &inst.inv_transform);
                let mut obj_rec = HitRecord::default();
                let mut range = *range;

                let hit = self.hit_primitive(inst.kind, &obj_ray, &mut range, &mut obj_rec);

                if hit {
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
        let mut hit_anything = false;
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
                let inst = &self.instances[current.first as usize + i];

                let obj_ray = transform_ray_to_object(ray, &inst.inv_transform);
                let mut obj_rec = HitRecord::default();
                let mut range = Range::new(t_int.start, closest);

                let hit = self.hit_primitive(inst.kind, &obj_ray, &mut range, &mut obj_rec);

                if hit {
                    hit_anything = true;
                    transform_hit_to_world(&mut obj_rec, &inst.inv_transform, ray);
                    obj_rec.mat = inst.material;
                    obj_rec.light_index = inst.light_index;
                    closest = obj_rec.t;
                    *rec = obj_rec;
                }
            }

            node += 1;
        }

        hit_anything
    }
}
