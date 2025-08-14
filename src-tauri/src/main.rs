// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{HashMap, HashSet};
use std::mem;
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use std::time::{Duration, Instant};
use std::thread;
use once_cell::sync::Lazy;
use tauri::{Manager, PhysicalSize, Window, WindowEvent, Runtime};

// FIX: 创建一个全局的、可被原子读写的“正在交互”状态旗标
static IS_INTERACTING: Lazy<Arc<AtomicBool>> = Lazy::new(|| Arc::new(AtomicBool::new(false)));
// FIX: 将 Mutex 包裹在 Arc 中，使其可以被安全地克隆和共享
static LAST_INTERACTION_TIME: Lazy<Arc<Mutex<Instant>>> = Lazy::new(|| Arc::new(Mutex::new(Instant::now())));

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

    fn render(&self) {
        match self.surface.get_current_texture() {
            Ok(output) => {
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
            }
            Err(e) => eprintln!("[wgpu] render error: {:?}", e),
        }
    }
}


fn main() {
    env_logger::init();
    tauri::Builder::default()
        .setup(|app| {
            let app_handle = app.handle().clone();
            // 克隆状态的 Arc 指针，以移动到新线程
            let is_interacting_clone = IS_INTERACTING.clone();
            let last_interaction_time_clone = LAST_INTERACTION_TIME.clone();

            // 启动唯一的、全局的“智能节拍器”线程
            thread::spawn(move || {
                loop {
                    let now = Instant::now();
                    let is_dragging = is_interacting_clone.load(Ordering::Relaxed);
                    
                    // 如果正在交互，且距离上次交互时间很短，则认为交互仍在继续
                    if is_dragging && now.duration_since(*last_interaction_time_clone.lock().unwrap()).as_millis() < 200 {
                        thread::sleep(Duration::from_millis(16)); // 交互时 10 FPS，保证UI顺滑
                    } else {
                        // 交互结束后，恢复全速渲染
                        if is_dragging {
                            is_interacting_clone.store(false, Ordering::Relaxed);
                        }
                        
                        let render_state = RENDER_STATE.lock().unwrap();
                        let labels: Vec<String> = render_state.keys().cloned().collect();
                        drop(render_state); // 尽快释放锁

                        for label in &labels {
                           if let Some(window) = app_handle.get_window(label) {
                                let label_clone = label.clone();
                                window.run_on_main_thread(move || {
                                    if let Some(state) = RENDER_STATE.lock().unwrap().get(&label_clone) {
                                        state.render();
                                    }
                                }).unwrap();
                            }
                        }
                        
                        // 根据是否有窗口需要渲染来决定休眠时间
                        if !labels.is_empty() {
                            thread::sleep(Duration::from_millis(16)); // 非交互时 ~60 FPS
                        } else {
                            thread::sleep(Duration::from_millis(16)); // 没有任何渲染窗口，可以更长时间休眠
                        }
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            // 更新交互状态
            match event {
                WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                    if window.label().starts_with("wgpu-window-") {
                        IS_INTERACTING.store(true, Ordering::Relaxed);
                        *LAST_INTERACTION_TIME.lock().unwrap() = Instant::now();
                    }
                }
                _ => {}
            }

            // 处理窗口生命周期
            if window.label().starts_with("wgpu-window-") {
                match event {
                    WindowEvent::CloseRequested { .. } => {
                        println!("Closing window '{}'", window.label());
                        RENDER_STATE.lock().unwrap().remove(window.label());
                        INITIALIZED_WINDOWS.lock().unwrap().remove(window.label());
                        // 关闭时也应停止交互状态
                        IS_INTERACTING.store(false, Ordering::Relaxed);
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