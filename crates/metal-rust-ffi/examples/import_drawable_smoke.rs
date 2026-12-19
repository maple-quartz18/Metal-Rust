//! Run on the macOS main thread to validate native drawable and layer imports.
use metal_rust_ffi::{Device, Drawable, LayerResidencySet};
use objc2_core_foundation::CGSize;
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLPixelFormat};
use objc2_quartz_core::CAMetalLayer;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let native = MTLCreateSystemDefaultDevice().ok_or("no Metal device")?;
    let layer = CAMetalLayer::layer();
    layer.setDevice(Some(&native));
    layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
    layer.setDrawableSize(CGSize::new(64.0, 64.0));
    let raw = layer.nextDrawable().ok_or("no drawable")?;
    // SAFETY: all objects are live on their owning thread and all resources use the same device.
    let (device, residency, drawable) = unsafe {
        (
            Device::from_mtl_device(&native),
            LayerResidencySet::from_cametal_layer(&layer).expect("layer residency"),
            Drawable::from_cametal_drawable(&raw),
        )
    };
    // SAFETY: this test has the sole presentation owner and holds the frame until the test exits.
    let imported = unsafe { drawable.as_cametal_drawable() };
    assert!(std::ptr::eq(imported, &*raw));
    assert_eq!(drawable.texture().width(), 64);
    let device = metal_rust::Device::from_ffi_device(device);
    let residency =
        metal_rust::quartz_core::LayerResidencySet::from_ffi_layer_residency_set(residency);
    let drawable = metal_rust::quartz_core::Drawable::from_ffi_drawable(drawable);
    let texture = drawable.texture();
    let queue = device.new_mtl4_command_queue()?;
    queue.add_layer_residency_set(&residency)?;
    let pass = metal_rust::metal4::RenderPassDescriptor::new()?;
    pass.set_color_attachment(0, &texture, metal_rust::ClearColor::new(0.2, 0.4, 0.6, 1.0))?;
    let allocator = device.new_mtl4_command_allocator()?;
    let mut command = device.new_mtl4_command_buffer()?.begin(&allocator, None)?;
    command.render_encoder(&pass, None)?.end()?;
    queue.wait_for_drawable(&drawable)?;
    let submission = queue.submit(vec![command.end()?], None)?;
    queue.signal_drawable(&drawable)?;
    drawable.present()?;
    submission.wait()?;
    queue.remove_layer_residency_set(&residency)?;
    println!("imported drawable Metal 4 render, signal, present and completion succeeded");
    Ok(())
}
