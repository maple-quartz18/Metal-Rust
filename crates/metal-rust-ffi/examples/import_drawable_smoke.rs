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
    let raw_residency = layer.residencySet();
    let weak_drawable = objc2::rc::Weak::new(&*raw);
    // SAFETY: all objects are live on their owning thread and all resources use the same device.
    let (device, residency, drawable) = unsafe {
        (
            Device::from_mtl_device(&native),
            LayerResidencySet::from_mtl_layer_residency_set(&raw_residency),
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
    // SAFETY: the queue stays on this thread, remains live, and this test has sole ownership of submission order.
    let native_queue = unsafe { queue.as_ffi_command_queue().as_mtl4_command_queue() };
    // SAFETY: native_queue is live and belongs to the same device and ordered submission stream.
    let imported_queue =
        unsafe { metal_rust_ffi::Metal4CommandQueue::from_mtl4_command_queue(native_queue) };
    // SAFETY: both wrappers are live and used only on their owning thread.
    assert!(std::ptr::eq(native_queue, unsafe {
        imported_queue.as_mtl4_command_queue()
    }));
    let queue = metal_rust::metal4::CommandQueue::from_ffi_command_queue(imported_queue);
    queue.add_layer_residency_set(&residency)?;
    let pass = metal_rust::metal4::RenderPassDescriptor::new()?;
    pass.set_color_attachment(0, &texture, metal_rust::ClearColor::new(0.2, 0.4, 0.6, 1.0))?;
    let allocator = device.new_mtl4_command_allocator()?;
    let mut command = device.new_mtl4_command_buffer()?.begin(&allocator, None)?;
    command.retain_drawable(&drawable);
    command.retain_layer_residency_set(&residency);
    command.render_encoder(&pass, None)?.end()?;
    let gate = device.new_shared_event()?;
    queue.wait_for_event(&gate.as_event(), 1)?;
    queue.wait_for_drawable(&drawable)?;
    let submission = queue.submit(vec![command.end()?], None)?;
    queue.signal_drawable(&drawable)?;
    drawable.present()?;
    drop(drawable);
    drop(raw);
    assert!(
        weak_drawable.load().is_some(),
        "in-flight drawable must remain live"
    );
    let signaler = device.new_mtl4_command_queue()?;
    signaler.signal_event(&gate.as_event(), 1)?;
    submission.wait()?;
    queue.remove_layer_residency_set(&residency)?;
    println!("imported drawable Metal 4 render, signal, present and completion succeeded");
    Ok(())
}
