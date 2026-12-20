//! Run on the process main thread: Metal 4 renders to a CAMetalLayer drawable.
#![forbid(unsafe_code)]
use metal_rust::metal4::RenderPassDescriptor;
use metal_rust::{ClearColor, Device, Layer, PixelFormat};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let device = Device::system_default().ok_or("no Metal device")?;
    let layer = Layer::with_device(&device)?;
    layer.set_pixel_format(PixelFormat::BGRA8_UNORM);
    layer.set_drawable_size(64.0, 64.0)?;
    let queue = device.new_mtl4_command_queue()?;
    let residency = layer.residency_set()?;
    queue.add_layer_residency_set(&residency)?;
    let drawable = layer.next_drawable()?;
    let texture = drawable.texture();
    let pass = RenderPassDescriptor::new()?;
    pass.set_color_attachment(0, &texture, ClearColor::new(0.2, 0.4, 0.6, 1.0))?;
    let allocator = device.new_mtl4_command_allocator()?;
    let mut commands = device.new_mtl4_command_buffer()?.begin(&allocator, None)?;
    commands.render_encoder(&pass, None)?.end()?;
    queue.wait_for_drawable(&drawable)?;
    let submission = queue.submit(vec![commands.end()?], None)?;
    queue.signal_drawable(&drawable)?;
    drawable.present()?;
    submission.wait()?;
    queue.remove_layer_residency_set(&residency)?;
    println!("Metal 4 drawable render, signal, present and GPU completion succeeded");
    Ok(())
}
