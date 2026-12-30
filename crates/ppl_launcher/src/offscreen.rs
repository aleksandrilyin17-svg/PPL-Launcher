//! Headless Offscreen GPU PNG Renderer for `--render-preview`, `--render-setup-preview`,
//! and `--render-update-preview` (zero visible window, full `wgpu` + `egui_wgpu` + 3D Avatar!).

use crate::app_ui::{ActiveTab, PplApp};
use crate::avatar3d::{Avatar3DRenderer, AvatarRenderTarget};
use crate::setup_ui::SetupUi;
use crate::theme;
use crate::update_ui::UpdateUi;
use ppl_core_lib::bbmodel;
use ppl_core_lib::bootstrap;
use ppl_core_lib::config_tune;
use ppl_core_lib::updater;
use std::path::Path;

struct OffscreenGpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    egui_renderer: egui_wgpu::Renderer,
    avatar_renderer: Avatar3DRenderer,
    target_tex: wgpu::Texture,
    target_view: wgpu::TextureView,
    width: u32,
    height: u32,
}

impl OffscreenGpu {
    fn new(width: u32, height: u32) -> Result<Self, String> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12 | wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..Default::default()
        });

        let adapter = pollster_block_on(async {
            if let Some(a) = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: None,
                    force_fallback_adapter: false,
                })
                .await
            {
                return Some(a);
            }
            instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    compatible_surface: None,
                    force_fallback_adapter: true,
                })
                .await
        })
        .ok_or_else(|| "No wgpu adapter available for offscreen rendering".to_string())?;

        let (device, queue) = pollster_block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("ppl_offscreen_dev"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
                memory_hints: Default::default(),
            },
            None,
        ))
        .map_err(|e| format!("wgpu request_device failed: {}", e))?;

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let egui_renderer = egui_wgpu::Renderer::new(&device, format, None, 1, false);
        let avatar_renderer = Avatar3DRenderer::new(&device);

        let target_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen_color"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target_view = target_tex.create_view(&Default::default());

        Ok(Self {
            device,
            queue,
            egui_renderer,
            avatar_renderer,
            target_tex,
            target_view,
            width,
            height,
        })
    }

    fn render_egui_frame(&mut self, ctx: &egui::Context, full_output: egui::FullOutput) {
        let tris = ctx.tessellate(full_output.shapes, 1.0);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.width, self.height],
            pixels_per_point: 1.0,
        };
        for (id, delta) in &full_output.textures_delta.set {
            self.egui_renderer.update_texture(&self.device, &self.queue, *id, delta);
        }
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("offscreen_egui_enc"),
        });
        self.egui_renderer
            .update_buffers(&self.device, &self.queue, &mut encoder, &tris, &screen);

        {
            let rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("offscreen_egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.039, g: 0.063, b: 0.078, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let mut rpass = rpass.forget_lifetime();
            self.egui_renderer.render(&mut rpass, &tris, &screen);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        for id in &full_output.textures_delta.free {
            self.egui_renderer.free_texture(id);
        }
    }

    fn readback_png(&self, out_path: &Path) -> Result<(), String> {
        let unpadded_bpr = self.width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bpr = ((unpadded_bpr + align - 1) / align) * align;
        let buf_size = (padded_bpr as u64) * (self.height as u64);

        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("offscreen_readback"),
            size: buf_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("offscreen_copy_enc"),
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.target_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bpr),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d { width: self.width, height: self.height, depth_or_array_layers: 1 },
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("map_async failed: {:?}", e))?;

        let mapped = slice.get_mapped_range();
        let mut rgba = vec![0u8; (self.width * self.height * 4) as usize];
        for y in 0..self.height as usize {
            let src_start = y * padded_bpr as usize;
            let dst_start = y * unpadded_bpr as usize;
            rgba[dst_start..dst_start + unpadded_bpr as usize]
                .copy_from_slice(&mapped[src_start..src_start + unpadded_bpr as usize]);
        }
        drop(mapped);
        staging.unmap();

        let mut png_bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png_bytes, self.width, self.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().map_err(|e| format!("PNG header: {}", e))?;
            writer
                .write_image_data(&rgba)
                .map_err(|e| format!("PNG write: {}", e))?;
        }
        config_tune::atomic_write_bytes(out_path, &png_bytes).map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub fn render_main_preview_png(out_path: &Path, tab: ActiveTab, state: &str) -> Result<(), String> {
    let (w, h) = (1120u32, 680u32);
    let mut gpu = OffscreenGpu::new(w, h)?;
    let ctx = egui::Context::default();
    theme::install_fonts_and_style(&ctx);

    let mut app = PplApp::new(true, None);
    app.apply_preview_state(tab, state);
    app.play_scene.step_physics(0.03);
    app.wardrobe_scene.step_physics(0.03);

    let mut play_rt: Option<AvatarRenderTarget> = None;
    let mut ward_rt: Option<AvatarRenderTarget> = None;

    // 3 frames: frame 0 discovers exact avatar rects & loads textures; frame 1-2 render crisp GPU 3D + UI
    for frame in 0..3 {
        let mut play_tid = None;
        let mut ward_tid = None;

        if let Some(r) = app.play_avatar_rect {
            let tid = gpu.avatar_renderer.ensure_target(
                &gpu.device,
                &mut gpu.egui_renderer,
                &mut play_rt,
                r.width().round() as u32,
                r.height().round() as u32,
            );
            if let Some(rt) = &play_rt {
                gpu.avatar_renderer.render(&gpu.device, &gpu.queue, &mut app.play_scene, rt);
            }
            play_tid = Some(tid);
        }
        if let Some(r) = app.wardrobe_avatar_rect {
            let tid = gpu.avatar_renderer.ensure_target(
                &gpu.device,
                &mut gpu.egui_renderer,
                &mut ward_rt,
                r.width().round() as u32,
                r.height().round() as u32,
            );
            if let Some(rt) = &ward_rt {
                gpu.avatar_renderer.render(&gpu.device, &gpu.queue, &mut app.wardrobe_scene, rt);
            }
            ward_tid = Some(tid);
        }

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(w as f32, h as f32),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |c| {
            app.draw(c, play_tid, ward_tid, 0.016);
        });
        if frame == 2 {
            gpu.render_egui_frame(&ctx, out);
        } else {
            for (id, delta) in &out.textures_delta.set {
                gpu.egui_renderer.update_texture(&gpu.device, &gpu.queue, *id, delta);
            }
        }
    }

    gpu.readback_png(out_path)
}

pub fn render_setup_preview_png(out_path: &Path) -> Result<(), String> {
    let (w, h) = (660u32, 568u32);
    let mut gpu = OffscreenGpu::new(w, h)?;
    let ctx = egui::Context::default();
    theme::install_fonts_and_style(&ctx);

    let mut setup = SetupUi::new(false, true);
    for frame in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(w as f32, h as f32),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |c| {
            let _ = setup.draw(c);
        });
        if frame == 1 {
            gpu.render_egui_frame(&ctx, out);
        } else {
            for (id, delta) in &out.textures_delta.set {
                gpu.egui_renderer.update_texture(&gpu.device, &gpu.queue, *id, delta);
            }
        }
    }
    gpu.readback_png(out_path)
}

pub fn render_update_preview_png(out_path: &Path) -> Result<(), String> {
    let (w, h) = (620u32, 548u32);
    let mut gpu = OffscreenGpu::new(w, h)?;
    let ctx = egui::Context::default();
    theme::install_fonts_and_style(&ctx);

    let logo_tex = bootstrap::load_logo_png_bytes()
        .and_then(|b| bbmodel::decode_png_rgba(&b))
        .map(|img| {
            let ci = egui::ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &img.data);
            ctx.load_texture("upd_prev_logo", ci, egui::TextureOptions::LINEAR)
        });
    let mut upd = UpdateUi::new(updater::create_preview_manifest(), false, true);

    for frame in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(w as f32, h as f32),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |c| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(c, |ui| {
                let rect = ui.max_rect();
                let _ = upd.draw_in_rect(ui, rect, logo_tex.as_ref());
            });
        });
        if frame == 1 {
            gpu.render_egui_frame(&ctx, out);
        } else {
            for (id, delta) in &out.textures_delta.set {
                gpu.egui_renderer.update_texture(&gpu.device, &gpu.queue, *id, delta);
            }
        }
    }
    gpu.readback_png(out_path)
}

/// Minimal zero-dependency `Future` executor for `wgpu` initialization (saves adding `pollster` crate).
pub fn pollster_block_on<F: std::future::Future>(fut: F) -> F::Output {
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
    fn dummy_raw_waker() -> RawWaker {
        fn no_op(_: *const ()) {}
        fn clone(_: *const ()) -> RawWaker { dummy_raw_waker() }
        static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, no_op, no_op, no_op);
        RawWaker::new(std::ptr::null(), &VTABLE)
    }
    let waker = unsafe { Waker::from_raw(dummy_raw_waker()) };
    let mut cx = Context::from_waker(&waker);
    let mut fut = Box::pin(fut);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(val) => return val,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}
