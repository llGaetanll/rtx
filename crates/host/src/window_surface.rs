use ouroboros::self_referencing;
use winit::window::Window;

/// A window together with the surface that borrows it.
#[self_referencing(pub_extras)]
pub struct WindowSurface {
    pub window: Box<Window>,
    #[borrows(window)]
    #[covariant]
    pub surface: wgpu::Surface<'this>,
}
