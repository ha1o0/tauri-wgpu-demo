// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use once_cell::sync::Lazy;
use std::collections::{HashMap, HashSet};
use std::mem;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Manager, PhysicalSize, Runtime, Window, WindowEvent};

// 用来存储每个窗口的渲染状态
static RENDER_STATE: Lazy<Mutex<HashMap<String, WgpuState>>> = Lazy::new(Default::default);
// 用来记录哪些窗口已经初始化了渲染器，防止重复初始化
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
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .unwrap();
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default(), None)
            .await
            .unwrap();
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
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let _render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear({
                            let t = self.start_time.elapsed().as_secs_f64();
                            wgpu::Color {
                                r: (0.5 * t.sin()) + 0.5,
                                g: (0.5 * t.cos()) + 0.5,
                                b: 0.3,
                                a: 1.0,
                            }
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

#[tauri::command]
fn render_frame(label: String, app: AppHandle) -> Result<(), String> {
    app.run_on_main_thread(move || {
        if let Some(state) = RENDER_STATE.lock().unwrap().get(&label) {
            state.render().ok();
        }
    })
    .map_err(|e| e.to_string())
}

fn main() {
    env_logger::init();
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![render_frame])
        .on_window_event(|window, event| {
            // FIX: 使用可靠的“检查并创建”模式
            let mut initialized = INITIALIZED_WINDOWS.lock().unwrap();
            if !initialized.contains(window.label()) && window.label() != "main" {
                println!(
                    "First event for window '{}', initializing renderer.",
                    window.label()
                );

                let window_clone = window.clone();
                window
                    .run_on_main_thread(move || {
                        let state = pollster::block_on(WgpuState::new(&window_clone));
                        RENDER_STATE
                            .lock()
                            .unwrap()
                            .insert(window_clone.label().to_string(), state);
                    })
                    .unwrap();

                // 将窗口标记为已初始化
                initialized.insert(window.label().to_string());
            }

            match event {
                WindowEvent::Resized(size) => {
                    let window_clone = window.clone();
                    let size_copy = *size;
                    window
                        .run_on_main_thread(move || {
                            if let Some(state) =
                                RENDER_STATE.lock().unwrap().get_mut(window_clone.label())
                            {
                                state.resize(size_copy);
                            }
                        })
                        .unwrap();
                }
                WindowEvent::CloseRequested { .. } => {
                    println!("Closing window '{}'", window.label());
                    RENDER_STATE.lock().unwrap().remove(window.label());
                    // 同样从已初始化集合中移除
                    initialized.remove(window.label());
                }
                _ => {}
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
