use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::F;
use rtx_prim::Point3;
use rtx_prim::Vec3;

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct BvhNode {
    pub min: [F; 3],

    pub exit: u32,

    pub max: [F; 3],

    pub first: u32,

    pub count: u32,

    pub _pad: [u32; 3],
}

unsafe impl Zeroable for BvhNode {}
unsafe impl Pod for BvhNode {}

const _: () = assert!(core::mem::size_of::<BvhNode>() == 48);

impl BvhNode {
    pub fn is_leaf(&self) -> bool {
        self.count != 0
    }
}

pub fn node_hit(node: &BvhNode, orig: Point3, inv_dir: Vec3, t_min: F, t_max: F) -> bool {
    let min = Vec3::new(node.min[0], node.min[1], node.min[2]);
    let max = Vec3::new(node.max[0], node.max[1], node.max[2]);

    let t0 = (min - orig) * inv_dir;
    let t1 = (max - orig) * inv_dir;

    let near = t0.min(t1).max_element().max(t_min);
    let far = t0.max(t1).min_element().min(t_max);

    near <= far
}

pub fn inv_dir(dir: Vec3) -> Vec3 {
    Vec3::ONE / dir
}

#[cfg(not(target_arch = "spirv"))]
pub use build::build;

#[cfg(not(target_arch = "spirv"))]
mod build {
    use rtx_prim::Aabb;
    use rtx_prim::F;

    use super::BvhNode;
    use crate::Instance;

    const COST_INSTANCE: F = 4.;

    const COST_NODE: F = 4.;

    const BINS: usize = 12;

    pub fn build(instances: &mut Vec<Instance>) -> Vec<BvhNode> {
        if instances.is_empty() {
            return Vec::new();
        }

        let boxes: Vec<Aabb> = instances.iter().map(Instance::world_bbox).collect();
        let mut order: Vec<usize> = (0..instances.len()).collect();

        let mut nodes = Vec::new();
        split(&mut order, &boxes, 0, &mut nodes);

        *instances = order.iter().map(|&i| instances[i]).collect();

        nodes
    }

    fn split(order: &mut [usize], boxes: &[Aabb], first: usize, nodes: &mut Vec<BvhNode>) {
        let bounds = bounds_of(order, boxes);

        let here = nodes.len();
        nodes.push(BvhNode {
            min: [bounds.x().start, bounds.y().start, bounds.z().start],
            exit: 0,
            max: [bounds.x().end, bounds.y().end, bounds.z().end],
            first: first as u32,
            count: 0,
            _pad: [0; 3],
        });

        match best_split(order, boxes, &bounds) {
            Some(split_at) if split_at.cost < order.len() as F * COST_INSTANCE => {
                let mid = partition(order, boxes, split_at.axis, split_at.bin);
                let (left, right) = order.split_at_mut(mid);

                split(left, boxes, first, nodes);
                split(right, boxes, first + mid, nodes);
            }
            _ => nodes[here].count = order.len() as u32,
        }

        nodes[here].exit = nodes.len() as u32;
    }

    struct Split {
        axis: usize,
        bin: usize,
        cost: F,
    }

    fn best_split(order: &[usize], boxes: &[Aabb], bounds: &Aabb) -> Option<Split> {
        let mut best: Option<Split> = None;

        for axis in 0..3 {
            let (lo, hi) = centroid_span(order, boxes, axis);
            if hi <= lo {
                continue;
            }

            let mut counts = [0usize; BINS];
            let mut bin_bounds: [Option<Aabb>; BINS] = Default::default();

            for &i in order {
                let b = bin_of(centroid(&boxes[i], axis), lo, hi);
                counts[b] += 1;
                bin_bounds[b] = Some(match &bin_bounds[b] {
                    Some(acc) => acc.union(&boxes[i]),
                    None => boxes[i].clone(),
                });
            }

            let mut left_count = [0usize; BINS];
            let mut left_area = [0.; BINS];
            let mut acc: Option<Aabb> = None;
            let mut running = 0;

            for b in 0..BINS {
                left_count[b] = running;
                left_area[b] = acc.as_ref().map_or(0., area);
                running += counts[b];
                acc = union_opt(acc, bin_bounds[b].as_ref());
            }

            let mut acc: Option<Aabb> = None;
            let mut right = 0;

            for b in (1..BINS).rev() {
                acc = union_opt(acc, bin_bounds[b].as_ref());
                right += counts[b];

                let left = left_count[b];
                if left == 0 || right == 0 {
                    continue;
                }

                let whole = area(bounds);
                let cost = COST_NODE
                    + (left_area[b] * left as F + area(acc.as_ref().unwrap()) * right as F) / whole
                        * COST_INSTANCE;

                if best.as_ref().is_none_or(|s| cost < s.cost) {
                    best = Some(Split { axis, bin: b, cost });
                }
            }
        }

        best
    }

    fn partition(order: &mut [usize], boxes: &[Aabb], axis: usize, bin: usize) -> usize {
        let (lo, hi) = centroid_span(order, boxes, axis);

        let mut mid = 0;
        for i in 0..order.len() {
            if bin_of(centroid(&boxes[order[i]], axis), lo, hi) < bin {
                order.swap(i, mid);
                mid += 1;
            }
        }

        debug_assert!(mid > 0 && mid < order.len(), "split into nothing");

        mid
    }

    fn bin_of(centroid: F, lo: F, hi: F) -> usize {
        let t = (centroid - lo) / (hi - lo);

        ((t * BINS as F) as usize).min(BINS - 1)
    }

    fn centroid_span(order: &[usize], boxes: &[Aabb], axis: usize) -> (F, F) {
        let mut lo = F::INFINITY;
        let mut hi = F::NEG_INFINITY;

        for &i in order {
            let c = centroid(&boxes[i], axis);
            lo = lo.min(c);
            hi = hi.max(c);
        }

        (lo, hi)
    }

    fn union_opt(acc: Option<Aabb>, next: Option<&Aabb>) -> Option<Aabb> {
        match (acc, next) {
            (Some(acc), Some(next)) => Some(acc.union(next)),
            (Some(acc), None) => Some(acc),
            (None, next) => next.cloned(),
        }
    }

    fn area(bbox: &Aabb) -> F {
        let dx = bbox.x().end - bbox.x().start;
        let dy = bbox.y().end - bbox.y().start;
        let dz = bbox.z().end - bbox.z().start;

        2. * (dx * dy + dy * dz + dz * dx)
    }

    fn bounds_of(order: &[usize], boxes: &[Aabb]) -> Aabb {
        let mut bounds = boxes[order[0]].clone();

        for &i in &order[1..] {
            bounds.union_mut(&boxes[i]);
        }

        bounds
    }

    fn centroid(bbox: &Aabb, axis: usize) -> F {
        (bbox[axis].start + bbox[axis].end) / 2.
    }
}
