//! 100% Native Rust Entrypoint for `PPL-Launcher.exe` (PepeLand 26.3 Fabric).
//! Zero .NET, zero WebView2, zero external DLLs — standalone single-file Windows 10/11 GUI
//! using `winit 0.30` + `wgpu 24` (DX12 / Vulkan / GL) + `egui 0.31` + native 3D GPU avatar.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_ui;
mod avatar3d;
mod fireworks_ui;
mod hub_ui;
mod offscreen;
mod settings_ui;
mod setup_ui;
mod skin_loader;
mod theme;
mod update_ui;

use app_ui::{ActiveTab, PplApp};
use avatar3d::{Avatar3DRenderer, AvatarRenderTarget};
use ppl_core_lib::bbmodel;
use ppl_core_lib::bootstrap;
use ppl_core_lib::holiday;
use ppl_core_lib::lang;
use ppl_core_lib::selftest;
use ppl_core_lib::updater;
use ppl_core_lib::win32_util;
use setup_ui::{SetupOutcome, SetupUi};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Icon, Window, WindowAttributes, WindowId};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // 1. Headless self-update helper (`--apply-update`) MUST run first before any GUI/bootstrap
    if has_flag(&args, "--apply-update") {
        let code = updater::run_apply_update_helper(&args);
        std::process::exit(code);
    }

    // Optional post-update cleanup
    if let Some(cleanup_file) = arg_value(&args, "--cleanup-file") {
        let pid = arg_value(&args, "--cleanup-pid")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let bak = arg_value(&args, "--cleanup-backup");
        updater::schedule_post_update_cleanup(pid, Some(cleanup_file), bak);
    }

    // Optional holiday date simulation (`--simulate-date 2027-01-01 00:00:05`)
    if let Some(sim) = arg_value(&args, "--simulate-date") {
        holiday::try_parse_and_set_simulated_date(&sim);
    }

    // 2. Headless `--self-test`
    if has_flag(&args, "--self-test") {
        win32_util::attach_parent_console();
        bootstrap::initialize(true);
        let out_file = arg_value(&args, "--self-test-out").map(PathBuf::from);
        let (all_ok, report) = selftest::run_all_self_tests(out_file.as_deref());
        print!("{}", report);
        std::process::exit(if all_ok { 0 } else { 1 });
    }

    // 3. Headless offscreen preview renderers (zero visible window flicker!)
    if let Some(out_png) = arg_value(&args, "--render-setup-preview") {
        win32_util::attach_parent_console();
        bootstrap::initialize(true);
        if let Err(e) = offscreen::render_setup_preview_png(&PathBuf::from(&out_png)) {
            eprintln!("render-setup-preview error: {}", e);
            std::process::exit(1);
        }
        println!("Rendered setup preview: {}", out_png);
        std::process::exit(0);
    }

    if let Some(out_png) = arg_value(&args, "--render-update-preview") {
        win32_util::attach_parent_console();
        bootstrap::initialize(true);
        if let Err(e) = offscreen::render_update_preview_png(&PathBuf::from(&out_png)) {
            eprintln!("render-update-preview error: {}", e);
            std::process::exit(1);
        }
        println!("Rendered update preview: {}", out_png);
        std::process::exit(0);
    }

    if let Some(out_png) = arg_value(&args, "--render-preview") {
        win32_util::attach_parent_console();
        bootstrap::initialize(true);
        let tab = arg_value(&args, "--tab")
            .map(|t| ActiveTab::from_arg(&t))
            .unwrap_or(ActiveTab::Play);
        let pstate = arg_value(&args, "--preview-state").unwrap_or_default();
        if let Err(e) = offscreen::render_main_preview_png(&PathBuf::from(&out_png), tab, &pstate) {
            eprintln!("render-preview error: {}", e);
            std::process::exit(1);
        }
        println!("Rendered preview ({}): {}", tab.as_str(), out_png);
        std::process::exit(0);
    }

    // 4. Interactive Launch
    let force_setup = has_flag(&args, "--setup");
    bootstrap::initialize(!force_setup);
    let saved_lang = bootstrap::saved_language();
    lang::set_is_ru(!saved_lang.eq_ignore_ascii_case("en"));

    let initial_banner = if let Some(prev) = arg_value(&args, "--updated-from") {
        Some(if lang::is_ru() {
            format!("Лаунчер успешно обновлён: v{} → v{}", prev, updater::APP_VERSION)
        } else {
            format!("Launcher updated: v{} → v{}", prev, updater::APP_VERSION)
        })
    } else if let Some(err) = arg_value(&args, "--update-failed") {
        Some(if lang::is_ru() {
            format!("Автообновление отменено: {}", err)
        } else {
            format!("Auto-update rolled back: {}", err)
        })
    } else {
        None
    };

    let mode = if force_setup || bootstrap::needs_first_run_setup() || bootstrap::needs_bundle_refresh() {
        RunMode::Setup(SetupUi::new(force_setup && bootstrap::is_setup_completed(), false))
    } else {
        RunMode::Main(Box::new(PplApp::new(false, initial_banner.clone())))
    };

    let event_loop = EventLoop::new().expect("failed to create Win32 event loop");
    let mut runner = LauncherRunner {
        mode,
        initial_banner,
        window: None,
        gpu: None,
        egui_ctx: egui::Context::default(),
        egui_state: None,
        play_rt: None,
        wardrobe_rt: None,
        last_frame: Instant::now(),
    };
    let _ = event_loop.run_app(&mut runner);
}

enum RunMode {
    Setup(SetupUi),
    Main(Box<PplApp>),
}

struct WindowGpu {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    egui_renderer: egui_wgpu::Renderer,
    avatar_renderer: Avatar3DRenderer,
}

impl WindowGpu {
    fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12 | wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..Default::default()
        });
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("create_surface failed: {}", e))?;

        let adapter = offscreen::pollster_block_on(async {
            if let Some(a) = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: Some(&surface),
                    force_fallback_adapter: false,
                })
                .await
            {
                return Some(a);
            }
            instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    compatible_surface: Some(&surface),
                    force_fallback_adapter: true,
                })
                .await
        })
        .ok_or_else(|| "No compatible GPU adapter found".to_string())?;

        let (device, queue) = offscreen::pollster_block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("ppl_main_device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
                memory_hints: Default::default(),
            },
            None,
        ))
        .map_err(|e| format!("request_device failed: {}", e))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let egui_renderer = egui_wgpu::Renderer::new(&device, format, None, 1, false);
        let avatar_renderer = Avatar3DRenderer::new(&device);

        Ok(Self {
            surface,
            device,
            queue,
            config,
            egui_renderer,
            avatar_renderer,
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 && (self.config.width != width || self.config.height != height) {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }
}

struct LauncherRunner {
    mode: RunMode,
    initial_banner: Option<String>,
    window: Option<Arc<Window>>,
    gpu: Option<WindowGpu>,
    egui_ctx: egui::Context,
    egui_state: Option<egui_winit::State>,
    play_rt: Option<AvatarRenderTarget>,
    wardrobe_rt: Option<AvatarRenderTarget>,
    last_frame: Instant,
}

impl LauncherRunner {
    fn create_window_for_mode(&mut self, event_loop: &ActiveEventLoop) {
        let (w, h, resizable, title) = match &self.mode {
            RunMode::Setup(_) => (660.0, 568.0, false, "PPL Launcher • Setup"),
            RunMode::Main(_) => (1120.0, 680.0, true, "PPL Launcher — PepeLand 26.3"),
        };

        let mut attrs = WindowAttributes::default()
            .with_title(title)
            .with_inner_size(LogicalSize::new(w, h))
            .with_decorations(false)
            .with_resizable(resizable);
        if resizable {
            attrs = attrs.with_min_inner_size(LogicalSize::new(980.0, 620.0));
        }
        if let Some(icon) = load_window_icon() {
            attrs = attrs.with_window_icon(Some(icon));
        }

        let win = Arc::new(event_loop.create_window(attrs).expect("create_window"));
        // Center on primary monitor
        if let Some(mon) = win.primary_monitor().or_else(|| win.current_monitor()) {
            let mpos = mon.position();
            let msz = mon.size();
            let wsz = win.outer_size();
            let cx = mpos.x + ((msz.width as i32 - wsz.width as i32) / 2).max(0);
            let cy = mpos.y + ((msz.height as i32 - wsz.height as i32) / 2).max(0);
            win.set_outer_position(PhysicalPosition::new(cx, cy));
        }

        theme::install_fonts_and_style(&self.egui_ctx);
        let egui_state = egui_winit::State::new(
            self.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &*win,
            Some(win.scale_factor() as f32),
            None,
            None,
        );
        let gpu = WindowGpu::new(win.clone()).expect("failed to initialize wgpu");

        self.window = Some(win);
        self.gpu = Some(gpu);
        self.egui_state = Some(egui_state);
        self.play_rt = None;
        self.wardrobe_rt = None;
    }

    fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f64().clamp(0.004, 0.05);
        self.last_frame = now;

        let (Some(win), Some(gpu), Some(egui_state)) = (&self.window, &mut self.gpu, &mut self.egui_state) else {
            return;
        };

        let mut switch_to_main = false;
        let mut should_exit = false;
        let mut req_drag = false;
        let mut req_min = false;
        let mut req_max = false;

        let mut play_tid = None;
        let mut ward_tid = None;
        let ppp = win.scale_factor() as f32;

        if let RunMode::Main(app) = &mut self.mode {
            app.poll_and_step();
            if let Some(r) = app.play_avatar_rect {
                let pw = (r.width() * ppp).round() as u32;
                let ph = (r.height() * ppp).round() as u32;
                let tid = gpu.avatar_renderer.ensure_target(&gpu.device, &mut gpu.egui_renderer, &mut self.play_rt, pw, ph);
                if let Some(rt) = &self.play_rt {
                    gpu.avatar_renderer.render(&gpu.device, &gpu.queue, &mut app.play_scene, rt);
                }
                play_tid = Some(tid);
            }
            if let Some(r) = app.wardrobe_avatar_rect {
                let pw = (r.width() * ppp).round() as u32;
                let ph = (r.height() * ppp).round() as u32;
                let tid = gpu.avatar_renderer.ensure_target(&gpu.device, &mut gpu.egui_renderer, &mut self.wardrobe_rt, pw, ph);
                if let Some(rt) = &self.wardrobe_rt {
                    gpu.avatar_renderer.render(&gpu.device, &gpu.queue, &mut app.wardrobe_scene, rt);
                }
                ward_tid = Some(tid);
            }
        }

        let raw_input = egui_state.take_egui_input(win);
        let full_output = self.egui_ctx.run(raw_input, |ctx| match &mut self.mode {
            RunMode::Setup(su) => {
                let out = su.draw(ctx);
                req_drag = su.drag_requested;
                match out {
                    SetupOutcome::Completed => switch_to_main = true,
                    SetupOutcome::Cancelled => should_exit = true,
                    SetupOutcome::Running => {}
                }
            }
            RunMode::Main(app) => {
                app.draw(ctx, play_tid, ward_tid, dt);
                req_drag = app.win_req.drag;
                req_min = app.win_req.minimize;
                req_max = app.win_req.toggle_maximize;
                should_exit = app.win_req.close;
            }
        });

        egui_state.handle_platform_output(win, full_output.platform_output);

        let tris = self.egui_ctx.tessellate(full_output.shapes, ppp);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [gpu.config.width, gpu.config.height],
            pixels_per_point: ppp,
        };
        for (id, delta) in &full_output.textures_delta.set {
            gpu.egui_renderer.update_texture(&gpu.device, &gpu.queue, *id, delta);
        }

        match gpu.surface.get_current_texture() {
            Ok(frame) => {
                let view = frame.texture.create_view(&Default::default());
                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("ppl_frame_enc"),
                });
                gpu.egui_renderer
                    .update_buffers(&gpu.device, &gpu.queue, &mut encoder, &tris, &screen);
                {
                    let rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("ppl_main_pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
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
                    gpu.egui_renderer.render(&mut rpass, &tris, &screen);
                }
                gpu.queue.submit(std::iter::once(encoder.finish()));
                frame.present();
            }
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                gpu.surface.configure(&gpu.device, &gpu.config);
            }
            Err(_) => {}
        }

        for id in &full_output.textures_delta.free {
            gpu.egui_renderer.free_texture(id);
        }

        if req_drag {
            let _ = win.drag_window();
        }
        if req_min {
            win.set_minimized(true);
        }
        if req_max {
            win.set_maximized(!win.is_maximized());
        }
        if should_exit {
            event_loop.exit();
            return;
        }
        if switch_to_main {
            let banner = self.initial_banner.clone();
            self.mode = RunMode::Main(Box::new(PplApp::new(false, banner)));
            self.gpu = None;
            self.egui_state = None;
            self.window = None;
            self.create_window_for_mode(event_loop);
        }
    }
}

impl ApplicationHandler for LauncherRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            self.create_window_for_mode(event_loop);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let (Some(win), Some(es)) = (&self.window, &mut self.egui_state) {
            let _ = es.on_window_event(win, &event);
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(new_size.width, new_size.height);
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame(event_loop);
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let needs_anim = match &self.mode {
            RunMode::Setup(s) => s.installing,
            RunMode::Main(app) => {
                matches!(app.active_tab, ActiveTab::Play | ActiveTab::Wardrobe)
                    || app.launching
                    || app.pack_installing
                    || app.signing_in
                    || app.fireworks.is_active()
                    || app.update_modal.as_ref().map(|m| m.downloading).unwrap_or(false)
            }
        };
        if needs_anim {
            event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(16)));
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(120)));
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

fn load_window_icon() -> Option<Icon> {
    let bytes = bootstrap::load_logo_png_bytes()?;
    let img = bbmodel::decode_png_rgba(&bytes)?;
    Icon::from_rgba(img.data, img.width, img.height).ok()
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a.eq_ignore_ascii_case(flag))
}

fn arg_value(args: &[String], key: &str) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        if args[i].eq_ignore_ascii_case(key) && i + 1 < args.len() {
            return Some(args[i + 1].clone());
        }
        i += 1;
    }
    None
}
