use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::F;
use rtx_prim::Point3;
use rtx_prim::Vec3;

/// One box of a bounding volume hierarchy over a scene's instances.
///
/// Nodes are stored in depth first order, so the hierarchy is walked without a
/// stack: a ray that enters a box moves on to the next node, and one that misses
/// jumps to `exit`.
///
/// Corners are arrays because `Vec3` differs in size between the host and the
/// shader.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct BvhNode {
    /// Low corner of the box.
    pub min: [F; 3],

    /// One past the last node of this node's subtree.
    pub exit: u32,

    /// High corner of the box.
    pub max: [F; 3],

    /// The first instance a leaf holds. Unused on an interior node.
    pub first: u32,

    /// How many instances a leaf holds. Zero on an interior node.
    pub count: u32,

    /// Fills the type out to its 16 byte GPU alignment.
    pub _pad: [u32; 3],
}

// SAFETY: `repr(C)` over floats and integers, with the padding written out as a
// field and every bit pattern valid.
unsafe impl Zeroable for BvhNode {}
unsafe impl Pod for BvhNode {}

const _: () = assert!(core::mem::size_of::<BvhNode>() == 48);

impl BvhNode {
    pub fn is_leaf(&self) -> bool {
        self.count != 0
    }
}

/// Whether a ray crosses the node's box between `t_min` and `t_max`.
///
/// `inv_dir` is the reciprocal of the ray's direction, from the function of that
/// name. An axis the ray runs parallel to is handled by the resulting infinities.
pub fn node_hit(node: &BvhNode, orig: Point3, inv_dir: Vec3, t_min: F, t_max: F) -> bool {
    let min = Vec3::new(node.min[0], node.min[1], node.min[2]);
    let max = Vec3::new(node.max[0], node.max[1], node.max[2]);

    let t0 = (min - orig) * inv_dir;
    let t1 = (max - orig) * inv_dir;

    let near = t0.min(t1).max_element().max(t_min);
    let far = t0.max(t1).min_element().min(t_max);

    near <= far
}

/// The reciprocal of a ray direction, for `node_hit`.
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

    /// Estimated cost of testing a ray against one instance.
    const COST_INSTANCE: F = 4.;

    /// Estimated cost of visiting one node, on the same scale. Tuned by benchmark.
    const COST_NODE: F = 4.;

    /// Number of buckets the instances are sorted into along each axis when looking for
    /// a split.
    const BINS: usize = 12;

    /// Build a hierarchy over `instances`, reordering them so that each leaf covers a
    /// contiguous run. Any index into `instances` from before the call is invalid.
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

    /// Append the subtree covering `order` to `nodes`. `first` is where its instances
    /// will start once they are reordered.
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

    /// A way to divide instances in two.
    struct Split {
        /// Axis the instances are divided along.
        axis: usize,

        /// First bucket of the upper half.
        bin: usize,

        /// Expected cost of a ray reaching the divided node.
        cost: F,
    }

    /// The cheapest split of `order` by the surface area heuristic, or `None` when the
    /// centers of all the boxes coincide.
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

    /// Move the instances below `bin` to the front of `order` and return how many there
    /// are.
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

    /// The bucket a center falls into, out of those spanning `lo` to `hi`.
    fn bin_of(centroid: F, lo: F, hi: F) -> usize {
        let t = (centroid - lo) / (hi - lo);

        ((t * BINS as F) as usize).min(BINS - 1)
    }

    /// The lowest and highest box center along an axis.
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

    /// The union of two boxes, either of which may be missing.
    fn union_opt(acc: Option<Aabb>, next: Option<&Aabb>) -> Option<Aabb> {
        match (acc, next) {
            (Some(acc), Some(next)) => Some(acc.union(next)),
            (Some(acc), None) => Some(acc),
            (None, next) => next.cloned(),
        }
    }

    /// The surface area of a box.
    fn area(bbox: &Aabb) -> F {
        let dx = bbox.x().end - bbox.x().start;
        let dy = bbox.y().end - bbox.y().start;
        let dz = bbox.z().end - bbox.z().start;

        2. * (dx * dy + dy * dz + dz * dx)
    }

    /// The smallest box containing every instance in `order`, which must not be empty.
    fn bounds_of(order: &[usize], boxes: &[Aabb]) -> Aabb {
        let mut bounds = boxes[order[0]].clone();

        for &i in &order[1..] {
            bounds.union_mut(&boxes[i]);
        }

        bounds
    }

    /// The center of a box along an axis.
    fn centroid(bbox: &Aabb, axis: usize) -> F {
        (bbox[axis].start + bbox[axis].end) / 2.
    }
}
