// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{HashMap, HashSet};
use std::mem;
use std::sync::Mutex;
use std::time::Instant;
use once_cell::sync::Lazy;
// FIX: 移除所有未使用的 import，只保留必要的
use tauri::{AppHandle, PhysicalSize, Window, WindowEvent, Runtime};

static RENDER_STATE: Lazy<Mutex<HashMap<String, WgpuState>>> = Lazy::new(Default::default);
// 使用一个 Set 来防止对同一个窗口的重复初始化
static PENDING_WINDOWS: Lazy<Mutex<HashSet<String>>> = Lazy::new(Default::default);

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

#[tauri::command]
fn render_frame(label: String, _app: AppHandle) {
    if let Some(state) = RENDER_STATE.lock().unwrap().get(&label) {
        // 渲染操作已经是主线程安全的，无需再次派发
        state.render().ok();
    }
}

fn main() {
    env_logger::init();
    tauri::Builder::default()
        // 不再需要 open_new_window 命令
        .invoke_handler(tauri::generate_handler![render_frame])
        .on_window_event(|window, event| {
            if window.label().starts_with("wgpu-window-") {
                match event {
                    WindowEvent::CloseRequested { .. } => {
                        println!("Closing window '{}'", window.label());
                        RENDER_STATE.lock().unwrap().remove(window.label());
                        PENDING_WINDOWS.lock().unwrap().remove(window.label());
                    }
                    WindowEvent::Resized(size) => {
                        if let Some(state) = RENDER_STATE.lock().unwrap().get_mut(window.label()) {
                            state.resize(*size);
                        }
                    }
                    _ => {
                        // 检查窗口是否正在等待初始化
                        let mut pending = PENDING_WINDOWS.lock().unwrap();
                        if !pending.contains(window.label()) {
                            // 标记为正在处理，防止多个事件重复触发
                            pending.insert(window.label().to_string());
                            
                            println!("First event for window '{}', initializing renderer.", window.label());
                            let window_clone = window.clone();
                            
                            // 在后台异步初始化 WGPU
                            tauri::async_runtime::spawn(async move {
                                let state = WgpuState::new(&window_clone).await;
                                RENDER_STATE.lock().unwrap().insert(window_clone.label().to_string(), state);
                                
                                // 初始化成功后，注入渲染循环
                                let webviews = window_clone.webviews();
                                if let Some(webview) = webviews.first() {
                                    webview.eval(&format!(r#"
                                        function renderLoop() {{
                                            window.__TAURI_INTERNALS__.invoke('render_frame', {{ label: '{}' }});
                                            requestAnimationFrame(renderLoop);
                                        }}
                                        requestAnimationFrame(renderLoop);
                                    "#, window_clone.label())).unwrap();
                                }
                            });
                        }
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}