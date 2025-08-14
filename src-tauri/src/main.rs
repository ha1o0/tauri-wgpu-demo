// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{HashMap, HashSet};
use std::mem;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use std::thread;
use once_cell::sync::Lazy;
use tauri::{Manager, PhysicalSize, Window, WindowEvent, Runtime};

static RENDER_STATE: Lazy<Mutex<HashMap<String, WgpuState>>> = Lazy::new(Default::default);
static INITIALIZED_WINDOWS: Lazy<Mutex<HashSet<String>>> = Lazy::new(Default::default);

struct WgpuState {
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    surface: wgpu::Surface<'static>,
    start_time: Instant,
}

impl WgpuState {
    async fn new<R: Runtime>(window: &Window<R>) -> Self {
        let size = window.inner_size().unwrap();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
        let surface = instance.create_surface(window).unwrap();
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions::default()).await.unwrap();
        let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor::default(), None).await.unwrap();
        let caps = surface.get_capabilities(&adapter);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: caps.formats[0],
            width: size.width,
            height: size.height,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        Self {
            device,
            queue,
            config,
            surface: unsafe { mem::transmute(surface) },
            start_time: Instant::now(),
        }
    }

    fn resize(&mut self, new_size: PhysicalSize<u32>) {
        if new_size.width > 0 && new_size.height > 0 {
            self.config.width = new_size.width;
            self.config.height = new_size.height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    fn render(&self) -> Result<(), wgpu::SurfaceError> {
        let output = self.surface.get_current_texture()?;
        let view = output.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let _render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear({
                            let t = self.start_time.elapsed().as_secs_f64();
                            wgpu::Color { r: (0.5 * t.sin()) + 0.5, g: (0.5 * t.cos()) + 0.5, b: 0.3, a: 1.0, }
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        output.present();
        Ok(())
    }
}

fn main() {
    env_logger::init();
    tauri::Builder::default()
        .setup(|app| {
            let app_handle = app.handle().clone();
            thread::spawn(move || {
                loop {
                    let render_state = RENDER_STATE.lock().unwrap();
                    // FIX: 我们只克隆 labels，这样可以在循环外释放锁
                    let labels: Vec<String> = render_state.keys().cloned().collect();
                    drop(render_state); // 尽快释放锁

                    for label in labels {
                        if let Some(window) = app_handle.get_window(&label) {
                             window.run_on_main_thread(move || {
                                if let Some(state) = RENDER_STATE.lock().unwrap().get(&label) {
                                    state.render().ok();
                                }
                            }).unwrap();
                        }
                    }
                    thread::sleep(Duration::from_millis(16));
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label().starts_with("wgpu-window-") {
                match event {
                    WindowEvent::CloseRequested { .. } => {
                        println!("Closing window '{}'", window.label());
                        RENDER_STATE.lock().unwrap().remove(window.label());
                        INITIALIZED_WINDOWS.lock().unwrap().remove(window.label());
                    }
                    WindowEvent::Resized(size) => {
                        let window_clone = window.clone();
                        let size_copy = *size;
                        window.run_on_main_thread(move || {
                            if let Some(state) = RENDER_STATE.lock().unwrap().get_mut(window_clone.label()) {
                                state.resize(size_copy);
                            }
                        }).unwrap();
                    }
                    _ => {
                        let mut initialized = INITIALIZED_WINDOWS.lock().unwrap();
                        if !initialized.contains(window.label()) {
                             println!("First event for window '{}', initializing renderer.", window.label());
                            let window_clone = window.clone();
                            initialized.insert(window.label().to_string());
                            
                            tauri::async_runtime::spawn(async move {
                                let state = WgpuState::new(&window_clone).await;
                                RENDER_STATE.lock().unwrap().insert(window_clone.label().to_string(), state);
                            });
                        }
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}