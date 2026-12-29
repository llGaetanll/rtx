use rtx_mat::Hit;
use rtx_mat::HitRecord;
use rtx_mat::Material;
use rtx_mat::MaterialTable;
use rtx_obj::Lights;
use rtx_obj::Scene;
use rtx_prim::Color;
use rtx_prim::F;
use rtx_prim::PI;
use rtx_prim::Point3;
use rtx_prim::RandState;
use rtx_prim::Range;
use rtx_prim::Ray;
use rtx_prim::Vec3;
use rtx_prim::Vec3Ext;
use rtx_prim::rand;
use rtx_spectrum::Observer;
use rtx_spectrum::ScaledCurve;
use rtx_spectrum::Spectrum;
use rtx_spectrum::Wavelengths;
use rtx_tex::TextureTable;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;

/// Number of bounces before russian roulette may end a path.
const RR_MIN_BOUNCE: u32 = 3;

/// Upper bound on a path's chance of surviving russian roulette.
const RR_MAX_SURVIVAL: F = 0.95;

/// Offset that keeps a ray from hitting the surface it leaves, relative to the size of
/// the coordinates involved.
const RAY_EPSILON_REL: F = 512.0 * F::EPSILON;

/// Smallest offset to use, for rays starting near the origin.
const RAY_EPSILON_MIN: F = 1e-4;

/// Fraction of the distance to a light that a shadow ray covers, stopping short of
/// the light itself.
const SHADOW_REACH: F = 1.0 - 1e-4;

/// The smallest `t` at which a ray from `orig` can hit something, large enough to skip
/// the surface it starts on.
///
/// `dir_len` is the length of the ray's direction. `came_from` is the length of the
/// ray that found `orig`, which adds to its rounding error.
pub fn ray_epsilon_at(orig: Point3, dir_len: F, came_from: F) -> F {
    let scale = orig.abs().max_element().max(came_from);
    let offset = (RAY_EPSILON_REL * scale).max(RAY_EPSILON_MIN);

    offset / dir_len
}

/// The smallest `t` at which `ray` can hit something, for a ray whose origin was given
/// rather than found by tracing.
pub fn ray_epsilon(ray: &Ray) -> F {
    ray_epsilon_at(ray.orig(), ray.dir().length(), 0.)
}

/// The weight of a sample drawn with density `pdf` when another strategy would have
/// drawn it with density `other`. The weights of the two strategies sum to one.
fn power_heuristic(pdf: F, other: F) -> F {
    let (a, b) = (pdf * pdf, other * other);

    if a + b <= 0. { 0. } else { a / (a + b) }
}

/// The density per unit solid angle with which a matte surface or a medium scatters
/// light towards the unit vector `dir`.
fn scatter_pdf(rec: &HitRecord, dir: Vec3) -> F {
    if rec.medium {
        1. / (4. * PI)
    } else {
        rec.norm.dot(dir).max(0.) / PI
    }
}

/// The settings a `Camera` is built from.
#[repr(C)]
pub struct CameraParams {
    /// Position of the camera.
    pub lookfrom: Point3,

    /// Point the camera looks at.
    pub lookat: Point3,

    /// The direction that appears as up. Must not be parallel to the view.
    pub vup: Vec3,

    /// Vertical field of view in degrees.
    pub fov_v: F,

    /// Aperture angle in degrees. Zero disables depth of field.
    pub defocus_angle: F,

    /// Distance to the plane of perfect focus.
    pub focus_dist: F,

    /// Rays per pixel.
    pub px_samples: u32,

    /// Maximum ray bounce depth.
    pub max_ray_bounce: u32,

    /// Width of the image in pixels.
    pub img_width: usize,

    /// Height of the image in pixels.
    pub img_height: usize,

    /// Color seen by a ray that escapes the scene.
    pub background: ScaledCurve,
}

/// A camera ready to trace the pixels of an image.
#[repr(C)]
pub struct Camera {
    pos: Point3,
    img_width: usize,
    img_height: usize,

    /// Step from one pixel to the next across the image.
    px_du: Vec3,

    /// Step from one pixel to the next down the image.
    px_dv: Vec3,

    /// Rays per pixel.
    pub px_samples: u32,

    /// Reciprocal of `px_samples`.
    px_sample_scale: F,

    pub max_ray_bounce: u32,

    /// Center of the top left pixel, in world space.
    px00_loc: Point3,

    defocus_angle: F,

    /// Horizontal radius of the lens.
    defocus_disk_u: Vec3,

    /// Vertical radius of the lens.
    defocus_disk_v: Vec3,

    background: ScaledCurve,
}

impl Camera {
    #[allow(clippy::too_many_arguments)]
    pub fn new(params: CameraParams) -> Self {
        let CameraParams {
            lookfrom,
            lookat,
            vup,
            fov_v,
            defocus_angle,
            focus_dist,
            px_samples,
            max_ray_bounce,
            img_width,
            img_height,
            background,
        } = params;

        let aspect_ratio = img_width as F / img_height as F;

        let px_sample_scale = 1.0 / px_samples as F;

        let theta = fov_v * 2. * PI / 360.;
        let h = (theta / 2.).tan();
        let viewport_height = 2.0 * h * focus_dist;
        let viewport_width = viewport_height * aspect_ratio;

        let w = (lookfrom - lookat).normalize();
        let u = w.cross(vup).normalize();
        let v = u.cross(w);

        let viewport_u = viewport_width * -u;
        let viewport_v = viewport_height * -v;

        let px_du = viewport_u / img_width as F;
        let px_dv = viewport_v / img_height as F;

        let viewport_upper_left =
            lookfrom - (focus_dist * w) - (viewport_u / 2.0) - (viewport_v / 2.0);
        let px00_loc = viewport_upper_left + 0.5 * (px_du + px_dv);

        let defocus_radius = focus_dist * ((defocus_angle / 2.) * 2. * PI / 360.).tan();
        let defocus_disk_u = u * defocus_radius;
        let defocus_disk_v = v * defocus_radius;

        Self {
            pos: lookfrom,
            img_width,
            img_height,
            px_du,
            px_dv,
            px_samples,
            px_sample_scale,
            max_ray_bounce,
            px00_loc,
            defocus_angle,
            defocus_disk_u,
            defocus_disk_v,
            background,
        }
    }

    /// The linear color of the pixel in row `i` and column `j`, averaged over all its
    /// samples.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        state: &mut RandState,
        i: usize,
        j: usize,
        mat_table: &MaterialTable<'_>,
        tex_table: &TextureTable<'_>,
        observer: &Observer<'_>,
        world: &Scene<'_>,
        lights: &Lights<'_>,
    ) -> Color {
        let mut color = Color::new(0., 0., 0.);

        for _ in 0..self.px_samples {
            let ray = self.get_ray(state, i, j);
            color += self.ray_color(state, mat_table, tex_table, observer, ray, world, lights, 0);
        }

        self.px_sample_scale * color
    }

    /// The light arriving along a ray, estimated by following one random path that starts
    /// at bounce `depth`. The path carries light at four wavelengths, and the result is the
    /// linear RGB they contribute.
    ///
    /// Lights are found both by aiming at them from matte surfaces and media and by
    /// bouncing into them, with the two weighted so that neither is counted twice.
    #[allow(clippy::too_many_arguments)]
    pub fn ray_color(
        &self,
        state: &mut RandState,
        mat_table: &MaterialTable<'_>,
        tex_table: &TextureTable<'_>,
        observer: &Observer<'_>,
        mut ray: Ray,
        world: &Scene<'_>,
        lights: &Lights<'_>,
        mut depth: u32,
    ) -> Color {
        let mut rec: HitRecord = Default::default();

        let mut wavelengths = observer.sample(state);
        let mut accumulated = Spectrum::ZERO;
        let mut throughput = Spectrum::ONE;

        let mut prev_specular = true;
        let mut prev_pdf_bsdf = 0.;

        let mut came_from = 0.;

        while depth <= self.max_ray_bounce {
            let mut range = Range::new(
                ray_epsilon_at(ray.orig(), ray.dir().length(), came_from),
                F::MAX,
            );

            if !world.hit(state, &ray, &mut range, &mut rec) {
                accumulated += throughput * self.background.at(wavelengths.micrometers);
                break;
            }

            let dir = ray.dir();
            let dist = rec.t * dir.length();

            let emission = mat_table.emitted(state, tex_table, &wavelengths, &rec);
            let weight = if prev_specular {
                1.
            } else {
                let pdf_light =
                    lights.pdf(rec.light_index as usize, ray.orig(), dir.normalize(), dist);

                power_heuristic(prev_pdf_bsdf, pdf_light)
            };
            accumulated += throughput * emission * weight;

            let mut scattered = Default::default();
            let mut attenuation = Default::default();
            if !mat_table.scatter(
                state,
                tex_table,
                &mut wavelengths,
                &ray,
                &rec,
                &mut scattered,
                &mut attenuation,
            ) {
                break;
            }

            let specular = mat_table.is_specular(&rec);

            if !specular {
                accumulated += throughput
                    * Self::direct_light(
                        state,
                        mat_table,
                        tex_table,
                        &wavelengths,
                        world,
                        lights,
                        &rec,
                        attenuation,
                        ray.time(),
                        dist,
                    );
            }

            throughput *= attenuation;

            if depth >= RR_MIN_BOUNCE {
                let p = throughput.max_element().min(RR_MAX_SURVIVAL);

                if rand::rand_f(state) >= p {
                    break;
                }

                throughput /= p;
            }

            prev_specular = specular;
            prev_pdf_bsdf = if specular {
                0.
            } else {
                scatter_pdf(&rec, scattered.dir().normalize())
            };

            ray = scattered;
            came_from = dist;
            depth += 1;
        }

        observer.color(&wavelengths, accumulated)
    }

    /// The light arriving straight from one randomly sampled light that a matte surface
    /// or medium scatters back along the ray that hit it.
    ///
    /// `albedo` is the fraction of light it scatters and `came_from` the length of that
    /// ray. Only valid for materials that scatter as `scatter_pdf` describes.
    #[allow(clippy::too_many_arguments)]
    fn direct_light(
        state: &mut RandState,
        mat_table: &MaterialTable<'_>,
        tex_table: &TextureTable<'_>,
        wavelengths: &Wavelengths,
        world: &Scene<'_>,
        lights: &Lights<'_>,
        rec: &HitRecord,
        albedo: Spectrum,
        time: F,
        came_from: F,
    ) -> Spectrum {
        let sample = lights.sample(state, rec.p);

        if sample.pdf <= 0. {
            return Spectrum::ZERO;
        }

        let pdf_bsdf = scatter_pdf(rec, sample.dir);
        if pdf_bsdf <= 0. {
            return Spectrum::ZERO;
        }

        let shadow = Ray::new(rec.p, sample.dir, time);
        let range = Range::new(
            ray_epsilon_at(shadow.orig(), 1., came_from),
            sample.dist * SHADOW_REACH,
        );
        if world.occluded(state, &shadow, &range) {
            return Spectrum::ZERO;
        }

        let mut light_rec = HitRecord {
            mat: lights.lights[sample.index].material(),
            front_face: true,
            u: sample.u,
            v: sample.v,
            ..Default::default()
        };
        light_rec.p = rec.p + sample.dir * sample.dist;

        let emitted = mat_table.emitted(state, tex_table, wavelengths, &light_rec);

        let weight = power_heuristic(sample.pdf, pdf_bsdf);

        albedo * emitted * (pdf_bsdf * weight / sample.pdf)
    }

    /// A linear color with gamma 2 applied.
    pub fn modify_color(color: Color) -> Color {
        let (x, y, z) = (color.x, color.y, color.z);

        Vec3::new(
            Self::linear_to_gamma(x),
            Self::linear_to_gamma(y),
            Self::linear_to_gamma(z),
        )
    }

    /// One channel with gamma 2 applied. Negative values become zero.
    fn linear_to_gamma(linear_channel: F) -> F {
        if linear_channel > 0. {
            linear_channel.sqrt()
        } else {
            0.
        }
    }

    /// A ray from a random point on the lens through a random point of the pixel in row
    /// `i` and column `j`.
    pub fn get_ray(&self, state: &mut RandState, i: usize, j: usize) -> Ray {
        let offset = Self::sample_square(state);

        let px_sample =
            self.px00_loc + ((i as F + offset.x) * self.px_dv) + ((j as F + offset.y) * self.px_du);

        let ray_origin = if self.defocus_angle <= 0. {
            self.pos
        } else {
            self.defocus_disk_sample(state)
        };

        let ray_direction = px_sample - ray_origin;
        let ray_time = rand::rand_f(state);

        Ray::new(ray_origin, ray_direction, ray_time)
    }

    /// A random point on the lens.
    fn defocus_disk_sample(&self, state: &mut RandState) -> Point3 {
        let p = Vec3::rand_unit_disk(state);

        self.pos + (p.x * self.defocus_disk_u) + (p.y * self.defocus_disk_v)
    }

    /// A random point in the unit square centered on the origin.
    fn sample_square(state: &mut RandState) -> Point3 {
        let x: F = rand::rand_f(state);
        let y: F = rand::rand_f(state);

        Point3::new(x - 0.5, y - 0.5, 0.)
    }
}
