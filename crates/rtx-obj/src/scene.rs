use rtx_mat::Hit;
use rtx_mat::HitRecord;
use rtx_mat::Isotropic;
use rtx_mat::NOT_A_LIGHT;
use rtx_mat::material_kind;
use rtx_prim::F;
use rtx_prim::KindSet;
use rtx_prim::RandState;
use rtx_prim::Range;
use rtx_prim::Ray;
use rtx_prim::rand;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;

use crate::BvhNode;
use crate::Instance;
use crate::bvh;
use crate::cross_unit_cube;
use crate::cross_unit_sphere;
use crate::hit_unit_cube;
use crate::hit_unit_quad;
use crate::hit_unit_sphere;
use crate::hit_unit_triangle;
use crate::primitive_kind;
use crate::transform_hit_to_world;
use crate::transform_ray_to_object;
use crate::unit_cube_surface;
use crate::unit_quad_surface;
use crate::unit_sphere_surface;
use crate::unit_triangle_surface;

/// Stands for no instance having been hit.
const NONE: usize = u32::MAX as usize;

/// The surfaces and media of a scene and the hierarchy used to search them.
#[derive(Default)]
pub struct Scene<'a> {
    pub instances: &'a [Instance],

    /// The hierarchy over `instances`, as returned by `bvh::build`.
    pub nodes: &'a [BvhNode],

    /// The materials of the media among `instances`.
    pub isotropics: &'a [Isotropic],

    /// The kinds of primitive in `instances`, all of which must be included.
    pub primitives: KindSet,

    /// The kinds of material in `instances`, used to tell media from surfaces.
    pub materials: KindSet,
}

impl<'a> Scene<'a> {
    /// A scene without media that can hold any kind of primitive.
    pub fn new(instances: &'a [Instance], nodes: &'a [BvhNode]) -> Self {
        Self {
            instances,
            nodes,
            ..Default::default()
        }
    }

    /// Whether an instance is filled with a medium rather than being a surface.
    fn is_medium(&self, inst: &Instance) -> bool {
        self.materials
            .admits(material_kind::ISOTROPIC, inst.material.kind)
    }

    /// Whether a ray hits the instance at `index` within `t_int`, or scatters inside it
    /// if it is a medium, which is random. `t` is set on a hit and otherwise left
    /// alone.
    fn hit_instance(
        &self,
        state: &mut RandState,
        index: usize,
        world_ray: &Ray,
        t_int: &Range<F>,
        t: &mut F,
    ) -> bool {
        let inst = &self.instances[index];
        let ray = transform_ray_to_object(world_ray, &inst.inv_transform);

        if self.is_medium(inst) {
            let mut crossing = Range::default();

            return self.cross_instance(inst, &ray, &mut crossing)
                && self.scatters_within(state, inst, world_ray, &crossing, t_int, t);
        }

        if self.primitives.admits(primitive_kind::SPHERE, inst.kind) {
            hit_unit_sphere(&ray, t_int, t)
        } else if self.primitives.admits(primitive_kind::QUAD, inst.kind) {
            hit_unit_quad(&ray, t_int, t)
        } else if self.primitives.admits(primitive_kind::TRIANGLE, inst.kind) {
            hit_unit_triangle(&ray, t_int, t)
        } else if self.primitives.admits(primitive_kind::CUBE, inst.kind) {
            hit_unit_cube(&ray, t_int, t)
        } else {
            false
        }
    }

    /// Whether the line along an object space ray passes through a solid instance,
    /// entering and leaving at `crossing`. False for primitives with no inside.
    fn cross_instance(&self, inst: &Instance, ray: &Ray, crossing: &mut Range<F>) -> bool {
        if self.primitives.admits(primitive_kind::SPHERE, inst.kind) {
            cross_unit_sphere(ray, crossing)
        } else if self.primitives.admits(primitive_kind::CUBE, inst.kind) {
            cross_unit_cube(ray, crossing)
        } else {
            false
        }
    }

    /// Whether a ray scatters inside a medium within `t_int`. If so, `t` is set to
    /// where.
    ///
    /// `ray` is in world space and `crossing` is where it enters and leaves the medium.
    /// The distance it travels before scattering is drawn at random, so a ray gets
    /// through with the probability that light does.
    fn scatters_within(
        &self,
        state: &mut RandState,
        inst: &Instance,
        ray: &Ray,
        crossing: &Range<F>,
        t_int: &Range<F>,
        t: &mut F,
    ) -> bool {
        let start = crossing.start.max(t_int.start);
        let end = crossing.end.min(t_int.end);
        if start >= end {
            return false;
        }

        let density = self.isotropics[inst.material.index as usize].density();
        let free_path = -(1. - rand::rand_f(state)).ln() / density;
        let scatter = start + free_path / ray.dir().length();
        if scatter >= end {
            return false;
        }

        *t = scatter;

        true
    }

    /// Fill in `rec` for a ray that hit the instance at `index` at `t`. Called once
    /// per ray, for the nearest hit only.
    fn surface(&self, index: usize, ray: &Ray, t: F, rec: &mut HitRecord) {
        let inst = &self.instances[index];

        rec.t = t;
        rec.mat = inst.material;
        rec.medium = self.is_medium(inst);

        if rec.medium {
            rec.p = ray.at(t);
            rec.u = 0.;
            rec.v = 0.;
            rec.light_index = NOT_A_LIGHT;

            return;
        }

        let p = transform_ray_to_object(ray, &inst.inv_transform).at(t);

        if self.primitives.admits(primitive_kind::SPHERE, inst.kind) {
            unit_sphere_surface(p, rec);
        } else if self.primitives.admits(primitive_kind::QUAD, inst.kind) {
            unit_quad_surface(p, rec);
        } else if self.primitives.admits(primitive_kind::TRIANGLE, inst.kind) {
            unit_triangle_surface(p, rec);
        } else if self.primitives.admits(primitive_kind::CUBE, inst.kind) {
            unit_cube_surface(p, rec);
        }

        rec.light_index = inst.light_index;
        transform_hit_to_world(rec, &inst.inv_transform, ray);
    }

    /// Whether anything lies along the ray within `range`. Cheaper than `hit`, since it
    /// stops at the first thing found.
    ///
    /// A medium blocks the ray at random, with the probability that light is lost in it.
    pub fn occluded(&self, state: &mut RandState, ray: &Ray, range: &Range<F>) -> bool {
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

                if self.hit_instance(state, index, ray, range, &mut 0.) {
                    return true;
                }
            }

            node += 1;
        }

        false
    }
}

impl Hit for Scene<'_> {
    fn hit(
        &self,
        state: &mut RandState,
        ray: &Ray,
        t_int: &mut Range<F>,
        rec: &mut HitRecord,
    ) -> bool {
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

                if self.hit_instance(state, index, ray, &range, &mut closest) {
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
