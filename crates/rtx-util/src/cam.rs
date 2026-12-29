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
use rtx_tex::TextureTable;
#[cfg(target_arch = "spirv")]
use spirv_std::num_traits::Float;

const RR_MIN_BOUNCE: u32 = 3;

const RR_MAX_SURVIVAL: F = 0.95;

const RAY_EPSILON_REL: F = 512.0 * F::EPSILON;

const RAY_EPSILON_MIN: F = 1e-4;

const SHADOW_REACH: F = 1.0 - 1e-4;

pub fn ray_epsilon_at(orig: Point3, dir_len: F, came_from: F) -> F {
    let scale = orig.abs().max_element().max(came_from);
    let offset = (RAY_EPSILON_REL * scale).max(RAY_EPSILON_MIN);

    offset / dir_len
}

pub fn ray_epsilon(ray: &Ray) -> F {
    ray_epsilon_at(ray.orig(), ray.dir().length(), 0.)
}

fn power_heuristic(pdf: F, other: F) -> F {
    let (a, b) = (pdf * pdf, other * other);

    if a + b <= 0. { 0. } else { a / (a + b) }
}

#[repr(C)]
pub struct CameraParams {
    pub lookfrom: Point3,

    pub lookat: Point3,

    pub vup: Vec3,

    pub fov_v: F,

    pub defocus_angle: F,

    pub focus_dist: F,

    pub px_samples: u32,

    pub max_ray_bounce: u32,

    pub img_width: usize,

    pub img_height: usize,

    pub background: Color,
}

#[repr(C)]
pub struct Camera {
    pos: Point3,

    img_width: usize,

    img_height: usize,

    px_du: Vec3,
    px_dv: Vec3,

    pub px_samples: u32,
    px_sample_scale: F,

    pub max_ray_bounce: u32,

    px00_loc: Point3,

    defocus_angle: F,

    defocus_disk_u: Vec3,

    defocus_disk_v: Vec3,

    background: Color,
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

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        state: &mut RandState,
        i: usize,
        j: usize,
        mat_table: &MaterialTable<'_>,
        tex_table: &TextureTable<'_>,
        world: &Scene<'_>,
        lights: &Lights<'_>,
    ) -> Color {
        let mut color = Color::new(0., 0., 0.);

        for _ in 0..self.px_samples {
            let ray = self.get_ray(state, i, j);
            color += self.ray_color(state, mat_table, tex_table, ray, world, lights, 0);
        }

        self.px_sample_scale * color
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ray_color(
        &self,
        state: &mut RandState,
        mat_table: &MaterialTable<'_>,
        tex_table: &TextureTable<'_>,
        mut ray: Ray,
        world: &Scene<'_>,
        lights: &Lights<'_>,
        mut depth: u32,
    ) -> Color {
        let mut rec: HitRecord = Default::default();

        let mut accumulated = Color::new(0., 0., 0.);
        let mut throughput = Color::new(1., 1., 1.);

        let mut prev_specular = true;
        let mut prev_pdf_bsdf = 0.;

        let mut came_from = 0.;

        while depth <= self.max_ray_bounce {
            let mut range = Range::new(
                ray_epsilon_at(ray.orig(), ray.dir().length(), came_from),
                F::MAX,
            );

            if !world.hit(&ray, &mut range, &mut rec) {
                accumulated += throughput * self.background;
                break;
            }

            let dir = ray.dir();
            let dist = rec.t * dir.length();

            let emission = mat_table.emitted(state, tex_table, &rec, rec.u, rec.v, rec.p);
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
                rec.norm.dot(scattered.dir().normalize()).max(0.) / PI
            };

            ray = scattered;
            came_from = dist;
            depth += 1;
        }

        accumulated
    }

    #[allow(clippy::too_many_arguments)]
    fn direct_light(
        state: &mut RandState,
        mat_table: &MaterialTable<'_>,
        tex_table: &TextureTable<'_>,
        world: &Scene<'_>,
        lights: &Lights<'_>,
        rec: &HitRecord,
        albedo: Color,
        time: F,
        came_from: F,
    ) -> Color {
        let sample = lights.sample(state, rec.p);

        if sample.pdf <= 0. {
            return Color::ZERO;
        }

        let cos_surf = rec.norm.dot(sample.dir);
        if cos_surf <= 0. {
            return Color::ZERO;
        }

        let shadow = Ray::new(rec.p, sample.dir, time);
        let range = Range::new(
            ray_epsilon_at(shadow.orig(), 1., came_from),
            sample.dist * SHADOW_REACH,
        );
        if world.occluded(&shadow, &range) {
            return Color::ZERO;
        }

        let mut light_rec = HitRecord {
            mat: lights.lights[sample.index].material(),
            front_face: true,
            ..Default::default()
        };
        light_rec.p = rec.p + sample.dir * sample.dist;

        let emitted = mat_table.emitted(
            state,
            tex_table,
            &light_rec,
            sample.u,
            sample.v,
            light_rec.p,
        );

        let pdf_bsdf = cos_surf / PI;
        let weight = power_heuristic(sample.pdf, pdf_bsdf);

        albedo * emitted * (cos_surf / PI * weight / sample.pdf)
    }

    pub fn modify_color(color: Color) -> Color {
        let (x, y, z) = (color.x, color.y, color.z);

        Vec3::new(
            Self::linear_to_gamma(x),
            Self::linear_to_gamma(y),
            Self::linear_to_gamma(z),
        )
    }

    fn linear_to_gamma(linear_channel: F) -> F {
        if linear_channel > 0. {
            linear_channel.sqrt()
        } else {
            0.
        }
    }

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

    fn defocus_disk_sample(&self, state: &mut RandState) -> Point3 {
        let p = Vec3::rand_unit_disk(state);

        self.pos + (p.x * self.defocus_disk_u) + (p.y * self.defocus_disk_v)
    }

    fn sample_square(state: &mut RandState) -> Point3 {
        let x: F = rand::rand_f(state);
        let y: F = rand::rand_f(state);

        Point3::new(x - 0.5, y - 0.5, 0.)
    }
}
