#![forbid(unsafe_code)]

use metal_rust::metal4::RenderPassDescriptor;
use metal_rust::{ClearColor, Device, Layer, PixelFormat};
use raw_window_handle::HasWindowHandle;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

const WINDOW_TITLE: &str = "Metal 4 presentation verification";

fn display_sync_override() -> Option<bool> {
    if std::env::args().any(|argument| argument == "--display-sync-on") {
        Some(true)
    } else if std::env::args().any(|argument| argument == "--display-sync-off") {
        Some(false)
    } else {
        None
    }
}

enum UserEvent {
    Presented {
        id: usize,
        time: Result<f64, String>,
    },
    CaptureWindow { presented: bool },
}

struct App {
    proxy: EventLoopProxy<UserEvent>,
    window: Option<Window>,
    layer: Option<Layer>,
    render_pending: bool,
    deadline: Instant,
    presented_callbacks: usize,
    last_presented_time: Option<f64>,
    capture_scheduled: bool,
}

impl App {
    fn attach(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let window = self.window.as_ref().ok_or("window missing")?;
        let device = Device::system_default().ok_or("no Metal device")?;
        let configured_layer = Layer::with_device(&device)?;
        if configured_layer.device().is_none() {
            return Err("CAMetalLayer::with_device did not retain the rendering device".into());
        }
        configured_layer.set_pixel_format(PixelFormat::BGRA8_UNORM);
        if configured_layer.pixel_format() != PixelFormat::BGRA8_UNORM {
            return Err("CAMetalLayer::with_device pixel-format round trip failed".into());
        }
        println!("main-thread CAMetalLayer::with_device and pixel-format round trip passed");
        drop(configured_layer);
        let layer = Layer::new()?;
        if layer.device().is_some() {
            return Err("new CAMetalLayer unexpectedly has a Metal device".into());
        }
        layer.set_pixel_format(PixelFormat::BGRA8_UNORM);
        if layer.pixel_format() != PixelFormat::BGRA8_UNORM {
            return Err("CAMetalLayer pixel-format round trip failed".into());
        }
        layer.set_framebuffer_only(false);
        if layer.framebuffer_only() {
            return Err("CAMetalLayer framebufferOnly=false was not retained".into());
        }
        layer.set_framebuffer_only(true);
        if !layer.framebuffer_only() {
            return Err("CAMetalLayer framebufferOnly=true was not retained".into());
        }
        let original_maximum = layer.maximum_drawable_count();
        if !(2..=3).contains(&original_maximum) {
            return Err(format!("unexpected maximumDrawableCount={original_maximum}").into());
        }
        let alternate_maximum = if original_maximum == 2 { 3 } else { 2 };
        layer.set_maximum_drawable_count(alternate_maximum)?;
        if layer.maximum_drawable_count() != alternate_maximum {
            return Err("CAMetalLayer maximumDrawableCount round trip failed".into());
        }
        layer.set_maximum_drawable_count(original_maximum)?;
        let original_display_sync = layer.display_sync_enabled();
        layer.set_display_sync_enabled(!original_display_sync);
        if layer.display_sync_enabled() == original_display_sync {
            return Err("CAMetalLayer displaySyncEnabled setter had no effect".into());
        }
        layer.set_display_sync_enabled(original_display_sync);
        if layer.display_sync_enabled() != original_display_sync {
            return Err("CAMetalLayer displaySyncEnabled restore failed".into());
        }
        if let Some(value) = display_sync_override() {
            layer.set_display_sync_enabled(value);
        }
        println!("Metal-Rust CAMetalLayer displaySyncEnabled={}", layer.display_sync_enabled());
        println!("main-thread CAMetalLayer::new and pixel-format configuration passed");
        layer.set_device(Some(&device));
        layer.set_drawable_size(640.0, 480.0)?;
        if layer.drawable_size() != (640.0, 480.0) {
            return Err("CAMetalLayer drawable-size round trip failed".into());
        }
        if layer.device().is_none() {
            return Err("CAMetalLayer set_device did not retain the rendering device".into());
        }
        println!("main-thread CAMetalLayer device, pixel format, framebuffer, drawable size/count, and display sync property round trips passed");
        layer.attach_to_window(window.window_handle()?)?;
        let legacy_drawable = layer.next_drawable()?;
        let legacy_queue = device.new_command_queue(None)?;
        let mut legacy_command = legacy_queue.command_buffer()?;
        legacy_command.present_drawable(&legacy_drawable);
        legacy_command.commit().wait()?;
        println!("main-thread legacy CAMetalLayer drawable acquisition and presentation passed");
        self.layer = Some(layer);
        self.render_pending = true;
        Ok(())
    }

    fn render(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let layer = self.layer.as_ref().ok_or("layer missing")?;
        let device = layer.device().ok_or("device missing")?;
        let queue = device.new_mtl4_command_queue()?;
        queue.add_residency_set(&layer.residency_set()?)?;
        let drawable = layer.next_drawable()?;
        let drawable_id = drawable.drawable_id()?;
        let proxy = self.proxy.clone();
        drawable.on_presented(move |drawable| {
            let time = drawable.presented_time().map_err(|error| error.to_string());
            let _ = proxy.send_event(UserEvent::Presented {
                id: drawable_id,
                time,
            });
        })?;

        let pass = RenderPassDescriptor::new()?;
        pass.set_color_attachment(0, &drawable.texture(), ClearColor::new(0.1, 0.6, 0.3, 1.0))?;
        let allocator = device.new_mtl4_command_allocator()?;
        let mut command = device.new_mtl4_command_buffer()?.begin(&allocator, None)?;
        command.render_encoder(&pass, None)?.end()?;

        // Metal 4 requires a queue-side wait before submitting commands that
        // write the drawable, then a signal before requesting presentation.
        queue.wait_for_drawable(&drawable)?;
        let submitted = queue.submit(vec![command.end()?], None)?;
        queue.signal_drawable(&drawable)?;
        drawable.present()?;
        submitted.wait()?;
        self.render_pending = false;
        Ok(())
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(WINDOW_TITLE)
            .with_inner_size(LogicalSize::new(640.0, 480.0));
        match event_loop.create_window(attrs) {
            Ok(window) => {
                window.set_visible(true);
                window.focus_window();
                self.window = Some(window);
            }
            Err(error) => {
                eprintln!("window creation failed: {error}");
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Presented { id, time: Ok(time) } => {
                self.presented_callbacks += 1;
                println!("presented callback id={id} time={time:.9}");
                if time.is_finite() && time > 0.0 {
                    self.last_presented_time = Some(time);
                }
                if !self.capture_scheduled {
                    self.capture_scheduled = true;
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(1));
                        let _ = proxy.send_event(UserEvent::CaptureWindow { presented: true });
                    });
                }
            }
            UserEvent::Presented {
                id,
                time: Err(error),
            } => {
                eprintln!("presented callback failed: {error}");
                eprintln!("drawable id={id}");
            }
            UserEvent::CaptureWindow { presented } => {
                if let Err(error) = std::process::Command::new("/usr/bin/swift")
                    .args([
                        "tools/metal4-window-smoke/CaptureWindow.swift",
                        WINDOW_TITLE,
                        "/tmp/metal4-window-smoke.png",
                    ])
                    .status()
                {
                    eprintln!("window capture helper failed: {error}");
                }
                if !presented {
                    eprintln!("window capture timed out before a presented callback");
                }
                event_loop.exit();
            }
        }
        if Instant::now() >= self.deadline {
            event_loop.exit();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(layer) = &self.layer {
                    let _ = layer.set_drawable_size(f64::from(size.width), f64::from(size.height));
                    self.render_pending = true;
                }
            }
            WindowEvent::RedrawRequested => {
                if self.layer.is_none()
                    && let Err(error) = self.attach()
                {
                    eprintln!("presentation setup failed: {error}");
                    event_loop.exit();
                    return;
                }
                self.render_pending = true;
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if Instant::now() >= self.deadline {
            event_loop.exit();
            return;
        }
        if self.render_pending {
            if let Err(error) = self.render() {
                eprintln!("render failed: {error}");
                event_loop.exit();
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(100),
            ));
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.deadline));
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let mut app = App {
        proxy: event_loop.create_proxy(),
        window: None,
        layer: None,
        render_pending: false,
        deadline: Instant::now() + Duration::from_secs(10),
        presented_callbacks: 0,
        last_presented_time: None,
        capture_scheduled: false,
    };
    let proxy = app.proxy.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        let _ = proxy.send_event(UserEvent::CaptureWindow { presented: false });
    });
    event_loop.run_app(&mut app)?;
    if app.presented_callbacks == 0 {
        return Err(format!(
            "window drawable had no presented callback; callbacks={}",
            app.presented_callbacks
        )
        .into());
    }
    if app.last_presented_time.is_none() {
        eprintln!(
            "window drawable presentedTime was zero in {} callbacks",
            app.presented_callbacks
        );
    }
    Ok(())
}
