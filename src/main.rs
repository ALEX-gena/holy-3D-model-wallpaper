mod dbus;
mod gfx;
mod pmx;
mod skel;
mod tex;

use std::ptr::NonNull;

use anyhow::{Context, Result};
use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_registry,
    output::{OutputHandler, OutputState},
    reexports::calloop::{EventLoop, channel},
    reexports::calloop_wayland_source::WaylandSource,
    reexports::client::{
        Connection, Proxy, QueueHandle,
        globals::registry_queue_init,
        protocol::{wl_output, wl_seat, wl_surface},
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{Capability, SeatHandler, SeatState},
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
};

struct App {
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    layer: LayerSurface,
    gpu: Gpu,
    size: (u32, u32),
    configured: bool,
    exit: bool,
}

struct Gpu {
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    surface: wgpu::Surface<'static>,
    format: wgpu::TextureFormat,
    renderer: gfx::Renderer,
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("info") => return info(args.get(1).context("usage: info <pmx>")?),
        Some("shot") => {
            let (m, out) = (args.get(1), args.get(2));
            let arm = args.get(3).and_then(|a| a.parse().ok()).unwrap_or(0.0);
            return shot(m.context("usage: shot <pmx> <png> [arm]")?, out.context("usage: shot <pmx> <png> [arm]")?, arm);
        }
        _ => {}
    }

    let conn = Connection::connect_to_env().context("no wayland display")?;
    let (globals, queue) = registry_queue_init(&conn)?;
    let qh = queue.handle();

    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor missing")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("layer shell missing")?;

    let wl_surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(
        &qh,
        wl_surface,
        Layer::Background,
        Some("holy-wallpaper"),
        None,
    );
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    layer.set_size(0, 0);
    layer.commit();

    let model_path = std::env::var("HOLY_MODEL")
        .unwrap_or_else(|_| "models/asteria/GirlsFrontline AsteriaDefault.pmx".into());
    let gpu = init_gpu(&conn, &layer, &model_path)?;

    let mut app = App {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        seats: SeatState::new(&globals, &qh),
        layer,
        gpu,
        size: (0, 0),
        configured: false,
        exit: false,
    };

    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), queue)
        .insert(event_loop.handle())
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    let (tx, rx) = channel::channel();
    event_loop
        .handle()
        .insert_source(rx, |ev, _, app| {
            if let channel::Event::Msg(f) = ev {
                app.focus(f);
            }
        })
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    dbus::spawn(tx)?;

    while !app.exit {
        event_loop.dispatch(None, &mut app)?;
    }
    Ok(())
}

fn info(path: &str) -> Result<()> {
    let m = pmx::load(&std::fs::read(path)?)?;
    println!("{}: {} verts, {} tris, {} textures, {} materials, {} bones",
        m.name, m.vertices.len(), m.indices.len() / 3, m.textures.len(), m.materials.len(), m.bones.len());
    for mat in &m.materials {
        println!("  {} idx={} tex={} toon={}", mat.name, mat.index_count, mat.texture,
            match mat.toon { pmx::Toon::Texture(i) => format!("tex{i}"), pmx::Toon::Shared(i) => format!("shared{i}") });
    }
    let dir = std::path::Path::new(path).parent().unwrap();
    for (i, t) in m.textures.iter().enumerate() {
        match tex::find(dir, t).and_then(|p| Ok(image::open(p)?)) {
            Ok(img) => println!("  tex{i} {t} {}x{}", img.width(), img.height()),
            Err(e) => println!("  tex{i} {t} FAILED: {e}"),
        }
    }
    if std::env::var("BONES").is_ok() {
        for (i, b) in m.bones.iter().enumerate() {
            println!("  b{i} {} parent={} layer={} flags={:#x} inherit={:?}", b.name, b.parent, b.layer, b.flags, b.inherit);
        }
    }
    let ik = m.bones.iter().filter(|b| b.ik.is_some()).count();
    println!("ik bones: {ik}");
    Ok(())
}

fn init_gpu(conn: &Connection, layer: &LayerSurface, model_path: &str) -> Result<Gpu> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(desc);

    let display = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(
        NonNull::new(conn.backend().display_ptr() as *mut _).context("null display")?,
    ));
    let window = RawWindowHandle::Wayland(WaylandWindowHandle::new(
        NonNull::new(layer.wl_surface().id().as_ptr() as *mut _).context("null surface")?,
    ));
    let surface = unsafe {
        instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(display),
            raw_window_handle: window,
        })?
    };

    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: Some(&surface),
        ..Default::default()
    }))
    .context("no adapter")?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;

    let format = surface
        .get_capabilities(&adapter)
        .formats
        .into_iter()
        .find(|f| matches!(f, wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Rgba8UnormSrgb))
        .context("no sRGB surface format")?;
    let model = pmx::load(&std::fs::read(model_path)?)?;
    let dir = std::path::Path::new(model_path).parent().unwrap();
    let renderer = gfx::Renderer::new(device.clone(), queue, format, &model, dir)?;

    Ok(Gpu { adapter, device, surface, format, renderer })
}

fn shot(model_path: &str, out: &str, arm: f32) -> Result<()> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;

    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let model = pmx::load(&std::fs::read(model_path)?)?;
    let dir = std::path::Path::new(model_path).parent().unwrap();
    let mut renderer = gfx::Renderer::new(device.clone(), queue.clone(), format, &model, dir)?;

    let skel = skel::Skeleton::new(&model.bones);
    let mut pose = skel::Pose::new(skel.len());
    let lower = glam::Quat::from_rotation_z(arm.to_radians());
    if let Some(i) = skel.find("左腕") {
        pose.rot[i] = lower;
    }
    if let Some(i) = skel.find("右腕") {
        pose.rot[i] = lower.inverse();
    }
    let mut mats = Vec::new();
    skel.skin(&pose, &mut mats);
    renderer.set_skin(&mats);

    let (w, h) = (1080u32, 1350u32);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    renderer.draw(&tex.create_view(&Default::default()), (w, h), wgpu::Color { r: 0.05, g: 0.08, b: 0.12, a: 1.0 });

    let row = w * 4;
    let padded = row.div_ceil(256) * 256;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (padded * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit(Some(enc.finish()));
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely())?;

    let data = buf.slice(..).get_mapped_range()?;
    let mut pixels = Vec::with_capacity((row * h) as usize);
    for y in 0..h {
        pixels.extend_from_slice(&data[(y * padded) as usize..(y * padded + row) as usize]);
    }
    image::RgbaImage::from_raw(w, h, pixels).unwrap().save(out)?;
    Ok(())
}

impl App {
    fn focus(&mut self, f: dbus::Focus) {
        println!("focus: {} | {}", f.class, f.title);
    }

    fn draw(&mut self) {
        let (w, h) = self.size;
        let g = &mut self.gpu;
        let caps = g.surface.get_capabilities(&g.adapter);
        let alpha = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else {
            wgpu::CompositeAlphaMode::Auto
        };
        g.surface.configure(
            &g.device,
            &wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: g.format,
                color_space: wgpu::SurfaceColorSpace::Auto,
                width: w,
                height: h,
                present_mode: wgpu::PresentMode::Fifo,
                desired_maximum_frame_latency: 2,
                alpha_mode: alpha,
                view_formats: vec![],
            },
        );

        let frame = match g.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => return,
        };
        let view = frame.texture.create_view(&Default::default());
        self.gpu.renderer.draw(&view, (w, h), wgpu::Color { r: 0.05, g: 0.08, b: 0.12, a: 1.0 });
        self.gpu.renderer.present(frame);
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        let (w, h) = configure.new_size;
        if w == 0 || h == 0 {
            return;
        }
        self.size = (w, h);
        self.configured = true;
        self.draw();
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, _: Capability) {}
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, _: Capability) {}
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

delegate_registry!(App);

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}

smithay_client_toolkit::delegate_dispatch2!(App);
