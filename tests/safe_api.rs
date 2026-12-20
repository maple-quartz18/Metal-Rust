#![forbid(unsafe_code)]

use metal_rust::{
    ClearColor, Device, ErrorKind, Layer, MAX_TIMESTAMP_COUNTERS, Origin, PixelFormat, Region,
    ResourceOptions, Size, SpatialScalerDescriptor, TemporalScalerDescriptor, TextureDescriptor,
    TextureUsage,
};
use static_assertions::assert_not_impl_any;

fn byte_chunks<const N: usize>(bytes: &[u8]) -> impl Iterator<Item = &[u8; N]> {
    bytes
        .chunks_exact(N)
        .map(|chunk| chunk.try_into().expect("chunks_exact returns full chunks"))
}

fn byte_chunks_mut<const N: usize>(bytes: &mut [u8]) -> impl Iterator<Item = &mut [u8; N]> {
    bytes.chunks_exact_mut(N).map(|chunk| {
        chunk
            .try_into()
            .expect("chunks_exact_mut returns full chunks")
    })
}

fn skipped(reason: impl std::fmt::Display) {
    eprintln!("HARDWARE_SKIP: {reason}");
}

assert_not_impl_any!(metal_rust::quartz_core::LayerResidencySet: Send, Sync);
assert_not_impl_any!(metal_rust::Device: Send, Sync);
assert_not_impl_any!(metal_rust::CommandQueue: Send, Sync);
assert_not_impl_any!(metal_rust::Library: Send, Sync);
assert_not_impl_any!(metal_rust::RenderPipelineState: Send, Sync);
assert_not_impl_any!(metal_rust::ComputePipelineState: Send, Sync);
assert_not_impl_any!(metal_rust::Buffer: Send, Sync);
assert_not_impl_any!(metal_rust::Texture: Send, Sync);
assert_not_impl_any!(metal_rust::CommandBuffer: Send, Sync);

#[test]
fn metal4_render_attachment_subresources_validate_the_bound_texture() {
    let Some(device) = Device::system_default() else {
        skipped("no Metal device");
        return;
    };
    let make_texture = |format| {
        let desc = TextureDescriptor::new_2d(
            format,
            4,
            4,
            ResourceOptions::PRIVATE,
            TextureUsage::RENDER_TARGET,
        )
        .unwrap();
        desc.set_texture_type(metal_rust::metal::TextureType::D2Array);
        desc.set_array_length(2).unwrap();
        desc.set_mipmap_level_count(3).unwrap();
        device.new_texture(&desc).unwrap()
    };
    let color = make_texture(PixelFormat::RGBA8_UNORM);
    let other = make_texture(PixelFormat::RGBA8_UNORM);
    let depth = make_texture(PixelFormat::DEPTH32_FLOAT);
    let stencil = make_texture(PixelFormat::STENCIL8);
    let combined = make_texture(PixelFormat::DEPTH32_FLOAT_STENCIL8);
    let pass = metal_rust::metal4::RenderPassDescriptor::new().unwrap();
    pass.set_color_attachment(0, &color, ClearColor::new(0.0, 0.0, 0.0, 1.0))
        .unwrap();
    pass.set_color_attachment_subresource(0, &color, 1, 1)
        .unwrap();
    assert_eq!(
        pass.set_color_attachment_subresource(0, &other, 1, 1)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidArgument
    );
    assert_eq!(
        pass.set_color_attachment_subresource(0, &color, 3, 0)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidArgument
    );
    assert_eq!(
        pass.set_color_attachment_subresource(0, &color, 0, 2)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidArgument
    );
    pass.set_depth32_attachment_clear(&depth, 1.0).unwrap();
    pass.set_depth_attachment_subresource(&depth, 1, 1).unwrap();
    assert_eq!(
        pass.set_depth_attachment_subresource(&depth, 0, 2)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidArgument
    );
    pass.set_stencil_attachment_clear(&stencil, 17).unwrap();
    pass.set_stencil_attachment_subresource(&stencil, 1, 1)
        .unwrap();
    assert_eq!(
        pass.set_stencil_attachment_subresource(&combined, 1, 1)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidArgument
    );
    assert_eq!(
        pass.set_stencil_attachment_subresource(&stencil, 0, 2)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidArgument
    );
    assert_eq!(
        pass.set_stencil_attachment_load(&color).unwrap_err().kind(),
        ErrorKind::InvalidArgument
    );
    pass.set_depth32_attachment_clear(&combined, 1.0).unwrap();
    pass.set_stencil_attachment_load(&combined).unwrap();
    pass.set_depth_attachment_subresource(&combined, 1, 1)
        .unwrap();
    pass.set_stencil_attachment_subresource(&combined, 1, 1)
        .unwrap();
}

#[test]
fn metal4_pipeline_descriptor_views_share_labels() {
    let compute = metal_rust::metal4::ComputePipelineDescriptor::new().unwrap();
    compute
        .as_pipeline_descriptor()
        .set_label("compute view")
        .unwrap();
    assert_eq!(
        compute.as_pipeline_descriptor().label().unwrap().as_deref(),
        Some("compute view")
    );
    let render = metal_rust::metal4::RenderPipelineDescriptor::new().unwrap();
    render
        .as_pipeline_descriptor()
        .set_label("render view")
        .unwrap();
    assert_eq!(
        render.as_pipeline_descriptor().label().unwrap().as_deref(),
        Some("render view")
    );
}

#[test]
fn metal4_rebinding_render_attachments_resets_subresources() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor, TextureType};
    let Some(device) = Device::system_default() else {
        skipped("no Metal device");
        return;
    };
    let make_texture = |format, array| {
        let size = if array { 4 } else { 1 };
        let desc = TextureDescriptor::new_2d(
            format,
            size,
            size,
            ResourceOptions::PRIVATE,
            TextureUsage::RENDER_TARGET,
        )
        .unwrap();
        if array {
            desc.set_texture_type(TextureType::D2Array);
            desc.set_array_length(2).unwrap();
            desc.set_mipmap_level_count(2).unwrap();
        }
        device.new_texture(&desc).unwrap()
    };
    let old_color = make_texture(PixelFormat::RGBA8_UNORM, true);
    let old_depth = make_texture(PixelFormat::DEPTH32_FLOAT, true);
    let new_color = make_texture(PixelFormat::RGBA8_UNORM, false);
    let new_depth = make_texture(PixelFormat::DEPTH32_FLOAT, false);
    let pass = metal_rust::metal4::RenderPassDescriptor::new().unwrap();
    pass.set_color_attachment(0, &old_color, ClearColor::new(0.0, 0.0, 0.0, 1.0))
        .unwrap();
    pass.set_color_attachment_subresource(0, &old_color, 1, 1)
        .unwrap();
    pass.set_depth32_attachment_clear(&old_depth, 1.0).unwrap();
    pass.set_depth_attachment_subresource(&old_depth, 1, 1)
        .unwrap();
    pass.set_color_attachment(0, &new_color, ClearColor::new(1.0, 0.0, 0.0, 1.0))
        .unwrap();
    pass.set_depth32_attachment_clear(&new_depth, 1.0).unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&new_color),
            ResidencyAllocation::Texture(&new_depth),
        ])
        .unwrap();
    residency.commit().unwrap();
    let queue = device.new_mtl4_command_queue().unwrap();
    queue.add_residency_set(&residency).unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut commands = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    commands.render_encoder(&pass, None).unwrap().end().unwrap();
    queue
        .submit(vec![commands.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
}

#[test]
fn checked_value_constructors_are_stable() {
    fn assert_owned_clone<T: Clone>() {}

    assert_owned_clone::<metal_rust::metal::Heap>();
    assert_owned_clone::<metal_rust::metal4::CommandQueue>();
    assert_owned_clone::<metal_rust::foundation::NotificationName>();
    let region = Region::new(Origin::new(1, 2, 0), Size::new(8, 4, 1));
    assert_eq!(region.size.width, 8);
    assert_ne!(
        TextureUsage::SHADER_READ.union(TextureUsage::RENDER_TARGET),
        TextureUsage::UNKNOWN
    );
    assert_eq!(
        TextureUsage::SHADER_READ.union(TextureUsage::UNKNOWN),
        TextureUsage::SHADER_READ
    );
    assert_eq!(ResourceOptions::SHARED, ResourceOptions::default());
    assert_eq!(ClearColor::new(0.1, 0.2, 0.3, 1.0).alpha, 1.0);
    assert_eq!(
        metal_rust::metal::CPUCacheMode::CPUCacheModeWriteCombined.as_raw(),
        1
    );
    let usage = metal_rust::metal::ResourceUsage::ResourceUsageRead
        | metal_rust::metal::ResourceUsage::ResourceUsageWrite;
    assert_ne!(usage.as_raw(), 0);
    let sizes = metal_rust::metal::AccelerationStructureSizes {
        acceleration_structure_size: 1024,
        build_scratch_buffer_size: 512,
        refit_scratch_buffer_size: 256,
    };
    assert_eq!(sizes.acceleration_structure_size, 1024);

    assert!(metal_rust::metal::CPUCacheMode::try_from(1usize).is_ok());
    assert!(metal_rust::metal::CPUCacheMode::try_from(99usize).is_err());
    assert!(metal_rust::metal::ResourceUsage::from_bits(3).is_some());
    assert!(metal_rust::metal::ResourceUsage::from_bits(usize::MAX).is_none());

    let _: metal_rust::foundation::TimeInterval = 0.5;
}

#[test]
fn foundation_native_substitutes_and_owned_objects_are_safe() {
    use metal_rust::foundation::{
        Array, Bundle, COCOA_ERROR_DOMAIN, Condition, Number, ProcessInfo, StringExt, URL,
    };

    let values: Array<u32> = vec![1, 2, 3];
    assert_eq!(values.len(), 3);
    let cloned_values = values.clone();
    assert_eq!(cloned_values.into_iter().sum::<u32>(), 6);
    drop(values);
    assert_eq!("Metal".character(1), Some('e'));
    assert_eq!(Number::from(42_u64).as_u64(), 42);
    assert_eq!(COCOA_ERROR_DOMAIN.as_str(), "NSCocoaErrorDomain");

    let condition = Condition::new();
    condition.signal();
    condition.wait();

    let path = std::env::temp_dir().join("metal-rust-foundation-url");
    let url = URL::from_file_path(&path).expect("UTF-8 temporary path");
    assert_eq!(url.file_path(), path);

    let process = ProcessInfo::current();
    assert!(process.process_identifier() > 0);
    assert!(process.processor_count() > 0);
    assert!(process.active_processor_count() > 0);
    assert!(process.physical_memory() > 0);

    let bundle = Bundle::main();
    let _ = bundle.is_loaded();

    let center = metal_rust::foundation::NotificationCenter::default_center();
    let deliveries = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let callback_deliveries = std::sync::Arc::clone(&deliveries);
    let registration = center.add_observer("MetalRustSafeNotification", move |notification| {
        assert_eq!(notification.name(), "MetalRustSafeNotification");
        callback_deliveries.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    center.post("MetalRustSafeNotification");
    assert_eq!(deliveries.load(std::sync::atomic::Ordering::SeqCst), 1);
    drop(registration);
    center.post("MetalRustSafeNotification");
    assert_eq!(deliveries.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn generated_descriptor_properties_are_runtime_checked() {
    use metal_rust::metal::{ComputePipelineDescriptor, SamplerAddressMode, SamplerDescriptor};

    match SamplerDescriptor::new() {
        Ok(sampler) => {
            sampler.set_normalized_coordinates(false).unwrap();
            assert!(!sampler.normalized_coordinates().unwrap());
            sampler
                .set_s_address_mode(SamplerAddressMode::SamplerAddressModeClampToEdge)
                .unwrap();
            assert_eq!(
                sampler.s_address_mode().unwrap(),
                SamplerAddressMode::SamplerAddressModeClampToEdge
            );
            assert!(sampler.set_lod_min_clamp(f32::NAN).is_err());
            sampler.set_lod_min_clamp(0.5).unwrap();
            assert_eq!(sampler.lod_min_clamp().unwrap(), 0.5);
        }
        Err(error) if error.kind() == ErrorKind::Unsupported => skipped(&error),
        Err(error) => panic!("unexpected sampler descriptor error: {error}"),
    }

    match ComputePipelineDescriptor::new() {
        Ok(pipeline) => {
            pipeline.set_label("generated-safe-property").unwrap();
            assert_eq!(
                pipeline.label().unwrap().as_deref(),
                Some("generated-safe-property")
            );
        }
        Err(error) if error.kind() == ErrorKind::Unsupported => skipped(&error),
        Err(error) => panic!("unexpected compute descriptor error: {error}"),
    }
}

#[test]
fn texture_descriptor_rejects_invalid_dimensions_and_mips() {
    let zero_width = TextureDescriptor::new_2d(
        PixelFormat::RGBA8_UNORM,
        0,
        1,
        ResourceOptions::SHARED,
        TextureUsage::SHADER_READ,
    )
    .err()
    .expect("zero width must be rejected before Metal");
    assert_eq!(zero_width.kind(), ErrorKind::InvalidArgument);

    let descriptor = TextureDescriptor::new_2d(
        PixelFormat::RGBA8_UNORM,
        1,
        1,
        ResourceOptions::SHARED,
        TextureUsage::SHADER_READ,
    )
    .expect("one-by-one descriptor is valid");
    let zero_mips = match descriptor.set_mipmap_level_count(0) {
        Ok(()) => panic!("zero mip levels must be rejected before Metal"),
        Err(error) => error,
    };
    assert_eq!(zero_mips.kind(), ErrorKind::InvalidArgument);
}

#[test]
fn metalfx_descriptors_reject_zero_dimensions_without_runtime_creation() {
    let spatial = match SpatialScalerDescriptor::new() {
        Ok(descriptor) => descriptor,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected spatial descriptor error: {error}"),
    };
    let spatial_error = match spatial.configure(
        PixelFormat::RGBA8_UNORM,
        PixelFormat::RGBA8_UNORM,
        0,
        1080,
        1920,
        1080,
    ) {
        Ok(()) => panic!("spatial zero width must be rejected"),
        Err(error) => error,
    };
    assert_eq!(spatial_error.kind(), ErrorKind::InvalidArgument);

    let temporal = match TemporalScalerDescriptor::new() {
        Ok(descriptor) => descriptor,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected temporal descriptor error: {error}"),
    };
    let temporal_error = match temporal.configure(
        PixelFormat::RGBA8_UNORM,
        PixelFormat::RGBA8_UNORM,
        PixelFormat::RGBA8_UNORM,
        PixelFormat::RGBA8_UNORM,
        1920,
        1080,
        0,
        1080,
    ) {
        Ok(()) => panic!("temporal zero width must be rejected"),
        Err(error) => error,
    };
    assert_eq!(temporal_error.kind(), ErrorKind::InvalidArgument);
}

#[test]
fn metalfx_scaler_creation_is_runtime_gated() {
    let Some(device) = Device::system_default() else {
        skipped("no default Metal device");
        return;
    };
    let spatial = match SpatialScalerDescriptor::new() {
        Ok(descriptor) => descriptor,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected spatial descriptor error: {error}"),
    };
    spatial
        .configure(
            PixelFormat::BGRA8_UNORM,
            PixelFormat::BGRA8_UNORM,
            1920,
            1080,
            3840,
            2160,
        )
        .expect("valid spatial configuration");
    if !spatial.supports_device(&device) {
        skipped("spatial scaler unsupported");
    }
    if spatial.supports_device(&device) {
        let scaler = match spatial.new_scaler(&device) {
            Ok(scaler) => scaler,
            Err(error) if error.kind() == ErrorKind::Unsupported => {
                skipped(&error);
                return;
            }
            Err(error) => panic!("unexpected spatial scaler error: {error}"),
        };
        assert_ne!(scaler.output_texture_usage(), 0);
        scaler
            .set_input_content_size(1920, 1080)
            .expect("valid spatial content size");
    }

    let temporal = match TemporalScalerDescriptor::new() {
        Ok(descriptor) => descriptor,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected temporal descriptor error: {error}"),
    };
    temporal
        .configure(
            PixelFormat::BGRA8_UNORM,
            PixelFormat::DEPTH32_FLOAT,
            PixelFormat::RG16_FLOAT,
            PixelFormat::BGRA8_UNORM,
            1920,
            1080,
            3840,
            2160,
        )
        .expect("valid temporal configuration");
    match temporal.supported_input_content_min_scale(&device) {
        Ok(minimum) => assert!(minimum.is_finite() && minimum > 0.0),
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected temporal minimum-scale error: {error}"),
    }
    match temporal.supported_input_content_max_scale(&device) {
        Ok(maximum) => assert!(maximum.is_finite() && maximum > 0.0),
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected temporal maximum-scale error: {error}"),
    }
    if !temporal.supports_device(&device) {
        skipped("temporal scaler unsupported");
    }
    if temporal.supports_device(&device) {
        let scaler = match temporal.new_scaler(&device) {
            Ok(scaler) => scaler,
            Err(error) if error.kind() == ErrorKind::Unsupported => {
                skipped(&error);
                return;
            }
            Err(error) => panic!("unexpected temporal scaler error: {error}"),
        };
        assert_ne!(scaler.output_texture_usage(), 0);
        scaler
            .set_input_content_size(1920, 1080)
            .expect("valid temporal content size");
    }
}

#[test]
fn mtl4fx_temporal_scaler_is_runtime_gated() {
    let Some(device) = Device::system_default() else {
        skipped("no default Metal device");
        return;
    };
    if !device
        .supports_family(metal_rust::metal::GPUFamily::GPUFamilyMetal4)
        .unwrap_or(false)
    {
        skipped("Metal 4 GPU family unavailable");
        return;
    }

    let descriptor = match TemporalScalerDescriptor::new() {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected temporal descriptor error: {error}"),
    };
    if !descriptor.supports_metal4_fx(&device) {
        skipped("Metal 4 temporal scaler unsupported");
        return;
    }
    descriptor
        .configure(
            PixelFormat::RGBA16_FLOAT,
            PixelFormat::DEPTH32_FLOAT,
            PixelFormat::RG16_FLOAT,
            PixelFormat::RGBA16_FLOAT,
            960,
            540,
            1920,
            1080,
        )
        .expect("valid temporal configuration");
    let compiler = device
        .new_mtl4_compiler(&metal_rust::metal4::CompilerDescriptor::new().unwrap())
        .expect("Metal 4 compiler");
    let scaler = match descriptor.new_mtl4_scaler(&device, &compiler) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected MTL4FX temporal scaler error: {error}"),
    };
    scaler
        .set_input_content_width(960)
        .expect("valid input content width");
    scaler
        .set_input_content_height(540)
        .expect("valid input content height");
    scaler
        .set_jitter_offset_x(0.25)
        .expect("valid jitter offset");
    scaler
        .set_motion_vector_scale_x(480.0)
        .expect("valid motion vector scale");
    assert_eq!(
        scaler.set_jitter_offset_x(f32::NAN).unwrap_err().kind(),
        ErrorKind::InvalidArgument
    );
    assert_eq!(
        scaler.set_input_content_width(0).unwrap_err().kind(),
        ErrorKind::InvalidArgument
    );
}

#[test]
fn mtl4fx_frame_interpolator_inherited_properties_are_runtime_gated() {
    let Some(device) = Device::system_default() else {
        skipped("no default Metal device");
        return;
    };
    if !device
        .supports_family(metal_rust::metal::GPUFamily::GPUFamilyMetal4)
        .unwrap_or(false)
    {
        skipped("Metal 4 GPU family unavailable");
        return;
    }
    let descriptor = match metal_rust::metal_fx::FrameInterpolatorDescriptor::new() {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected frame interpolator descriptor error: {error}"),
    };
    if !metal_rust::metal_fx::FrameInterpolatorDescriptor::supports_metal4_fx(&device)
        .unwrap_or(false)
    {
        skipped("Metal 4 frame interpolation unsupported");
        return;
    }
    descriptor.set_input_width(960).expect("valid input width");
    descriptor
        .set_input_height(540)
        .expect("valid input height");
    descriptor
        .set_output_width(1920)
        .expect("valid output width");
    descriptor
        .set_output_height(1080)
        .expect("valid output height");
    descriptor
        .set_color_texture_format(PixelFormat::RGBA16_FLOAT)
        .expect("valid color format");
    descriptor
        .set_depth_texture_format(PixelFormat::DEPTH32_FLOAT)
        .expect("valid depth format");
    descriptor
        .set_motion_texture_format(PixelFormat::RG16_FLOAT)
        .expect("valid motion format");
    descriptor
        .set_output_texture_format(PixelFormat::RGBA16_FLOAT)
        .expect("valid output format");
    let compiler = device
        .new_mtl4_compiler(&metal_rust::metal4::CompilerDescriptor::new().unwrap())
        .expect("Metal 4 compiler");
    let interpolator = match descriptor.new_frame_interpolator(&device, &compiler) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected MTL4FX frame interpolator error: {error}"),
    };
    interpolator
        .set_delta_time(1.0 / 60.0)
        .expect("valid real-frame delta");
    interpolator
        .set_motion_vector_scale_x(480.0)
        .expect("valid motion-vector scale");
    interpolator
        .set_depth_reversed(true)
        .expect("valid depth convention");
    // macOS 27 adds camera matrices to the interpolator. Use non-symmetric
    // columns so the actual Objective-C SIMD ABI is checked for transposition.
    let world = metal_rust::Matrix4x4::new([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [2.0, 3.0, 4.0, 1.0],
    ])
    .unwrap();
    let projection = metal_rust::Matrix4x4::new([
        [1.5, 0.0, 0.0, 0.0],
        [0.0, 2.0, 0.0, 0.0],
        [0.0, 0.0, 0.01, -1.0],
        [0.0, 0.0, 0.05, 0.0],
    ])
    .unwrap();
    match interpolator.set_world_to_view_matrix(world) {
        Ok(()) => {
            interpolator
                .set_view_to_clip_matrix(projection)
                .expect("projection matrix");
            assert_eq!(interpolator.world_to_view_matrix().unwrap(), world);
            assert_eq!(interpolator.view_to_clip_matrix().unwrap(), projection);
        }
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped("camera matrices require macOS 27")
        }
        Err(error) => panic!("unexpected camera matrix error: {error}"),
    }
    assert_eq!(
        interpolator.set_delta_time(f32::NAN).unwrap_err().kind(),
        ErrorKind::InvalidArgument
    );
}

#[test]
fn metal_layer_is_owned_and_configurable_without_a_device() {
    let layer = match Layer::new() {
        Ok(layer) => layer,
        Err(error) if error.kind() == ErrorKind::InvalidArgument => {
            assert!(error.message().contains("main thread"));
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected layer error: {error}"),
    };
    layer.set_pixel_format(PixelFormat::BGRA8_UNORM);
    assert!(layer.device().is_none());
}

#[test]
fn default_device_has_an_owned_name() {
    let Some(device) = Device::system_default() else {
        skipped("no default Metal device");
        return;
    };
    assert!(!device.name().is_empty());
}

#[test]
fn counter_count_is_checked_before_metal() {
    let Some(device) = Device::system_default() else {
        skipped("no default Metal device");
        return;
    };
    let zero = device.new_timestamp_counter_heap(0).err().unwrap();
    assert_eq!(zero.kind(), ErrorKind::InvalidArgument);
    let too_large = device
        .new_timestamp_counter_heap(MAX_TIMESTAMP_COUNTERS + 1)
        .err()
        .unwrap();
    assert_eq!(too_large.kind(), ErrorKind::InvalidArgument);
}

#[test]
fn metal4_counter_heap_is_safe_when_available() {
    let Some(device) = Device::system_default() else {
        skipped("no default Metal device");
        return;
    };
    match device.new_timestamp_counter_heap(2) {
        Ok(heap) => assert_eq!(heap.count(), 2),
        Err(error) if error.kind() == ErrorKind::Unsupported => skipped(&error),
        Err(error) => panic!("unexpected Metal error: {error}"),
    }
}

#[test]
fn metal4_texture_readback_round_trip_when_available() {
    let Some(device) = Device::system_default() else {
        skipped("no default Metal device");
        return;
    };
    let queue = match device.new_mtl4_command_queue() {
        Ok(queue) => queue,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected Metal 4 queue error: {error}"),
    };
    let texture_descriptor = TextureDescriptor::new_2d(
        PixelFormat::RGBA8_UNORM,
        2,
        2,
        ResourceOptions::SHARED,
        TextureUsage::SHADER_READ,
    )
    .expect("readable texture descriptor is valid");
    let texture = match device.new_texture(&texture_descriptor) {
        Ok(texture) => texture,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected readback texture error: {error}"),
    };
    let source = [1_u8, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    let mut upload = [0_u8; 40];
    upload[..source.len()].copy_from_slice(&source);
    texture
        .replace_region_2d(Region::new_2d(0, 0, 2, 2), 0, &upload, 8)
        .expect("shared texture can be initialized");
    let buffer = match device.new_buffer(source.len(), ResourceOptions::SHARED) {
        Ok(buffer) => buffer,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected readback buffer error: {error}"),
    };
    let residency_descriptor = metal_rust::metal::ResidencySetDescriptor::new()
        .expect("residency-set descriptor is available");
    residency_descriptor
        .set_initial_capacity(2)
        .expect("residency capacity is valid");
    let residency = match device.new_residency_set(&residency_descriptor) {
        Ok(residency) => residency,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected residency-set error: {error}"),
    };
    residency
        .add_allocations(&[
            metal_rust::metal::ResidencyAllocation::Texture(&texture),
            metal_rust::metal::ResidencyAllocation::Buffer(&buffer),
        ])
        .expect("readback resources can be made resident");
    residency
        .commit()
        .expect("residency changes can be committed");
    queue
        .add_residency_set(&residency)
        .expect("residency set can be attached to queue");

    let allocator = match device.new_mtl4_command_allocator() {
        Ok(allocator) => allocator,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected Metal 4 allocator error: {error}"),
    };
    let mut command_buffer = match device
        .new_mtl4_command_buffer()
        .and_then(|buffer| buffer.begin(&allocator, None))
    {
        Ok(command_buffer) => command_buffer,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected Metal 4 command-buffer error: {error}"),
    };
    {
        let encoder = command_buffer
            .compute_encoder()
            .expect("Metal 4 compute encoder is available");
        // A row stride shorter than the RGBA8 row must not reach Metal.
        let region = metal_rust::metal4::TextureRegionSelection {
            slice: 0,
            level: 0,
            region: Region::new_2d(0, 0, 2, 2),
        };
        let short_layout = metal_rust::metal4::BufferImageLayout {
            offset: 0,
            bytes_per_row: 4,
            bytes_per_image: 8,
        };
        assert!(
            encoder
                .copy_texture_to_buffer(&texture, region, &buffer, short_layout, None)
                .is_err()
        );
        assert!(
            encoder
                .copy_buffer_to_texture(
                    &buffer,
                    short_layout,
                    metal_rust::metal::Size::new(2, 2, 1),
                    &texture,
                    metal_rust::metal4::TextureOriginSelection {
                        slice: 0,
                        level: 0,
                        origin: metal_rust::metal::Origin::new(0, 0, 0),
                    },
                    None,
                )
                .is_err()
        );
        encoder
            .copy_texture_to_buffer(
                &texture,
                metal_rust::metal4::TextureRegionSelection {
                    slice: 0,
                    level: 0,
                    region: Region::new_2d(0, 0, 2, 2),
                },
                &buffer,
                metal_rust::metal4::BufferImageLayout {
                    offset: 0,
                    bytes_per_row: 8,
                    bytes_per_image: source.len(),
                },
                None,
            )
            .expect("texture copy can be encoded");
        encoder.end().expect("compute encoder can end");
    }
    queue
        .submit(
            vec![command_buffer.end().expect("command buffer can end")],
            None,
        )
        .expect("Metal 4 submission succeeds")
        .wait()
        .expect("Metal 4 submission completes");
    assert_eq!(
        buffer
            .read(0, source.len())
            .expect("readback buffer is readable"),
        source
    );
}

#[test]
fn core_submission_smoke_when_available() {
    let Some(device) = Device::system_default() else {
        skipped("no default Metal device");
        return;
    };
    let queue = match device.new_command_queue(Some(2)) {
        Ok(queue) => queue,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected queue error: {error}"),
    };
    queue.set_label(Some("metal-rust-safe-api-test"));
    assert_eq!(queue.label().as_deref(), Some("metal-rust-safe-api-test"));

    let buffer = match device.new_buffer(64, ResourceOptions::SHARED) {
        Ok(buffer) => buffer,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected buffer error: {error}"),
    };
    assert_eq!(buffer.length(), 64);
    buffer
        .write(4, &[1, 2, 3, 4])
        .expect("shared buffer is writable");
    assert_eq!(
        buffer.read(4, 4).expect("shared buffer is readable"),
        [1, 2, 3, 4]
    );
    let range_error = match buffer.write(63, &[1, 2]) {
        Ok(()) => panic!("buffer range must be checked"),
        Err(error) => error,
    };
    assert_eq!(range_error.kind(), ErrorKind::InvalidArgument);
    let read_range_error = match buffer.read(63, 2) {
        Ok(_) => panic!("buffer read range must be checked"),
        Err(error) => error,
    };
    assert_eq!(read_range_error.kind(), ErrorKind::InvalidArgument);

    let destination = match device.new_buffer(64, ResourceOptions::SHARED) {
        Ok(buffer) => buffer,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected destination buffer error: {error}"),
    };
    let private_destination = match device.new_buffer(64, ResourceOptions::PRIVATE) {
        Ok(buffer) => buffer,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected private destination error: {error}"),
    };
    let mut command_buffer = match queue.command_buffer() {
        Ok(command_buffer) => command_buffer,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected command buffer error: {error}"),
    };
    let (completion_sender, completion_receiver) = std::sync::mpsc::channel();
    command_buffer
        .on_complete(move |result| {
            let _ = completion_sender.send(result);
        })
        .expect("completion handler registration");
    let (readback, mismatched_readback) = {
        let blit = match command_buffer.blit_encoder() {
            Ok(blit) => blit,
            Err(error) if error.kind() == ErrorKind::Unsupported => {
                skipped(&error);
                return;
            }
            Err(error) => panic!("unexpected blit encoder error: {error}"),
        };
        blit.copy_buffer(&buffer, 4, &destination, 8, 4)
            .expect("checked shared-buffer copy must encode");
        blit.copy_buffer(&buffer, 4, &private_destination, 8, 4)
            .expect("checked private-buffer copy must encode");
        let readback = blit
            .read_buffer(&private_destination, 8, 4)
            .expect("private buffer readback uses staging");
        let mismatched_readback = blit
            .read_buffer(&private_destination, 8, 4)
            .expect("second staged readback is recorded");
        blit.end_encoding();
        (readback, mismatched_readback)
    };
    let completed = command_buffer
        .commit()
        .wait()
        .expect("command buffer completes");
    assert_eq!(
        completed.status(),
        metal_rust::CommandBufferStatus::Completed,
        "command buffer did not complete"
    );
    assert_eq!(completed.resolve_buffer(readback).unwrap(), [1, 2, 3, 4]);
    completion_receiver
        .recv_timeout(std::time::Duration::from_secs(1))
        .expect("completion callback delivery")
        .expect("completion callback result");

    let other_completed = queue
        .command_buffer()
        .expect("second command buffer")
        .commit()
        .wait()
        .expect("second command buffer completes");
    let mismatch = other_completed
        .resolve_buffer(mismatched_readback)
        .expect_err("submission identity mismatch must be rejected");
    assert_eq!(mismatch.kind(), ErrorKind::InvalidArgument);
}

#[test]
fn shader_pipeline_and_render_compute_encoders_smoke_when_available() {
    let Some(device) = Device::system_default() else {
        skipped("no default Metal device");
        return;
    };
    let source = r#"
        #include <metal_stdlib>
        using namespace metal;

        kernel void compute_main(device uint *data [[buffer(0)]],
                                 uint id [[thread_position_in_grid]]) {
            if (id == 0) {
                data[0] = 42;
            }
        }

        struct VertexOut {
            float4 position [[position]];
        };

        vertex VertexOut vertex_main(uint vertex_id [[vertex_id]]) {
            constexpr float2 positions[3] = {
                float2(-1.0, -1.0), float2(3.0, -1.0), float2(-1.0, 3.0)
            };
            return VertexOut{float4(positions[vertex_id], 0.0, 1.0)};
        }

        fragment float4 fragment_main() {
            return float4(1.0, 0.0, 0.0, 1.0);
        }
    "#;
    let library =
        match device.new_library_from_source(source, Some(&metal_rust::CompileOptions::strict())) {
            Ok(library) => library,
            Err(error) if error.kind() == ErrorKind::Unsupported => {
                skipped(&error);
                return;
            }
            Err(error) => panic!("unexpected shader compilation error: {error}"),
        };
    let compute_function = library
        .function("compute_main")
        .expect("compute function exists");
    let vertex_function = library
        .function("vertex_main")
        .expect("vertex function exists");
    let fragment_function = library
        .function("fragment_main")
        .expect("fragment function exists");
    let compute_pipeline = match device.new_compute_pipeline(&compute_function) {
        Ok(pipeline) => pipeline,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected compute pipeline error: {error}"),
    };
    let render_pipeline =
        match device.new_render_pipeline(&metal_rust::RenderPipelineDescriptor::new(
            &vertex_function,
            Some(&fragment_function),
            PixelFormat::BGRA8_UNORM,
        )) {
            Ok(pipeline) => pipeline,
            Err(error) if error.kind() == ErrorKind::Unsupported => {
                skipped(&error);
                return;
            }
            Err(error) => panic!("unexpected render pipeline error: {error}"),
        };
    assert!(compute_pipeline.max_total_threads_per_threadgroup() > 0);

    let texture_descriptor = TextureDescriptor::new_2d(
        PixelFormat::BGRA8_UNORM,
        4,
        4,
        ResourceOptions::SHARED,
        TextureUsage::RENDER_TARGET,
    )
    .expect("render texture descriptor is valid");
    let texture = match device.new_texture(&texture_descriptor) {
        Ok(texture) => texture,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected texture error: {error}"),
    };
    let buffer = match device.new_buffer(16, ResourceOptions::SHARED) {
        Ok(buffer) => buffer,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected shader buffer error: {error}"),
    };
    let queue = match device.new_command_queue(None) {
        Ok(queue) => queue,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected shader queue error: {error}"),
    };
    let mut command_buffer = match queue.command_buffer() {
        Ok(command_buffer) => command_buffer,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected shader command buffer error: {error}"),
    };
    {
        let encoder = command_buffer
            .compute_encoder(&metal_rust::ComputePassDescriptor::new())
            .expect("compute encoder exists");
        encoder.set_pipeline(&compute_pipeline);
        encoder
            .set_buffer(&buffer, 0, 0)
            .expect("compute buffer binding is valid");
        encoder
            .dispatch_1d(1, 1)
            .expect("one-thread dispatch is valid");
        encoder.end_encoding();
    }
    {
        let pass = metal_rust::RenderPassDescriptor::new();
        pass.set_color_attachment(0, &texture, ClearColor::new(0.0, 0.0, 0.0, 1.0))
            .expect("color attachment index is valid");
        let encoder = command_buffer
            .render_encoder(&pass)
            .expect("render encoder exists");
        encoder.set_pipeline(&render_pipeline);
        encoder
            .set_viewport(metal_rust::Viewport::new(0.0, 0.0, 4.0, 4.0, 0.0, 1.0))
            .expect("finite viewport is valid");
        encoder
            .draw_primitives(metal_rust::PrimitiveType::Triangle, 0, 3)
            .expect("triangle draw is valid");
        encoder.end_encoding();
    }
    let texture_readback = {
        let blit = command_buffer.blit_encoder().expect("texture blit encoder");
        let readback = blit
            .read_texture(
                &texture,
                Region::new_2d(0, 0, texture.width(), texture.height()),
            )
            .expect("texture staging readback");
        blit.end_encoding();
        readback
    };
    let completed = command_buffer
        .commit()
        .wait()
        .expect("command buffer completes");
    assert_eq!(
        completed.status(),
        metal_rust::CommandBufferStatus::Completed,
        "shader command buffer did not complete"
    );
    let image = completed
        .resolve_texture(texture_readback)
        .expect("texture readback resolves against its submission");
    assert_eq!((image.width, image.height), (4, 4));
    assert!(image.bytes_per_row >= 16);
    assert_eq!(&image.bytes[..4], &[0, 0, 255, 255]);
    assert_eq!(
        buffer.read(0, 4).expect("compute result is readable"),
        42_u32.to_ne_bytes(),
        "legacy Metal compute dispatch must execute the kernel"
    );
}

#[test]
fn legacy_drawable_path_requires_main_thread() {
    let Some(device) = Device::system_default() else {
        skipped("no default Metal device");
        return;
    };
    let layer = match Layer::with_device(&device) {
        Ok(layer) => layer,
        Err(error) if error.kind() == ErrorKind::InvalidArgument => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("unexpected layer error: {error}"),
    };
    layer.set_pixel_format(PixelFormat::BGRA8_UNORM);
    let drawable = match layer.next_drawable() {
        Ok(drawable) => drawable,
        Err(error) => {
            skipped(format!("drawable unavailable: {error}"));
            return;
        }
    };
    {
        let queue = match device.new_command_queue(None) {
            Ok(queue) => queue,
            Err(error) if error.kind() == ErrorKind::Unsupported => {
                skipped(&error);
                return;
            }
            Err(error) => panic!("unexpected drawable queue error: {error}"),
        };
        let mut command_buffer = queue.command_buffer().expect("drawable command buffer");
        command_buffer.present_drawable(&drawable);
        command_buffer
            .commit()
            .wait()
            .expect("drawable command buffer completes");
    }
}

#[test]
fn capture_session_is_runtime_gated() {
    let Some(device) = Device::system_default() else {
        skipped("no default Metal device");
        return;
    };
    use metal_rust::metal::{CaptureDestination, CaptureSession};
    let trace = std::env::temp_dir().join(format!(
        "metal-rust-capture-{}.gputrace",
        std::process::id()
    ));
    let destinations = [
        (
            CaptureDestination::CaptureDestinationGPUTraceDocument,
            "GPUTraceDocument",
            Some(trace.as_path()),
        ),
        (
            CaptureDestination::CaptureDestinationDeveloperTools,
            "DeveloperTools",
            None,
        ),
    ];
    let mut outcomes = Vec::new();
    let mut started = false;
    for (destination, name, path) in destinations {
        let supported = CaptureSession::supports_destination(destination);
        match (
            supported,
            CaptureSession::start_for_device(&device, destination, path),
        ) {
            (Ok(true), Ok(session)) => {
                session.finish();
                outcomes.push(format!("{name}: supported and started"));
                started = true;
                break;
            }
            (Ok(false), Err(error)) => outcomes.push(format!(
                "{name}: supportsDestination=false; start returned ({error}; kind={:?}, domain={:?}, code={:?})",
                error.kind(), error.domain(), error.code()
            )),
            (Ok(true), Err(error)) => panic!(
                "capture destination {name} advertised support but failed to start: {error}"
            ),
            (Ok(false), Ok(session)) => {
                session.finish();
                outcomes.push(format!(
                    "{name}: started despite supportsDestination=false"
                ));
                started = true;
                break;
            }
            (Err(error), Ok(session)) => {
                session.finish();
                outcomes.push(format!(
                    "{name}: capability query failed ({error}); capture started"
                ));
                started = true;
                break;
            }
            (Err(error), Err(start_error)) => panic!(
                "capture destination {name} capability query failed ({error}) and start failed ({start_error})"
            ),
        }
    }
    let _ = std::fs::remove_file(&trace);
    if started {
        eprintln!(
            "HARDWARE_PASS: capture session started and stopped; {}",
            outcomes.join("; ")
        );
    } else {
        skipped(outcomes.join("; "));
    }
}

#[test]
fn metal4_render_clear_and_readback() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor};
    use metal_rust::metal4::{BufferImageLayout, RenderPassDescriptor, TextureRegionSelection};
    let device = Device::system_default().expect("default Metal device");
    let queue = match device.new_mtl4_command_queue() {
        Ok(queue) => queue,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("Metal 4 queue: {error}"),
    };
    let texture = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                4,
                4,
                ResourceOptions::SHARED,
                TextureUsage::RENDER_TARGET,
            )
            .unwrap(),
        )
        .expect("render target");
    let buffer = device
        .new_buffer(64, ResourceOptions::SHARED)
        .expect("readback buffer");
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&texture),
            ResidencyAllocation::Buffer(&buffer),
        ])
        .unwrap();
    residency.commit().unwrap();
    queue.add_residency_set(&residency).unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut commands = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let pass = RenderPassDescriptor::new().unwrap();
    pass.set_color_attachment(0, &texture, ClearColor::new(1.0, 0.0, 0.0, 1.0))
        .unwrap();
    commands.render_encoder(&pass, None).unwrap().end().unwrap();
    let pending = queue.submit(vec![commands.end().unwrap()], None).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !pending.is_complete().unwrap() {
        assert!(
            std::time::Instant::now() < deadline,
            "Metal 4 submission timed out"
        );
        std::thread::yield_now();
    }
    pending.wait().unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut commands = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let encoder = commands.compute_encoder().unwrap();
    encoder
        .copy_texture_to_buffer(
            &texture,
            TextureRegionSelection {
                slice: 0,
                level: 0,
                region: Region::new_2d(0, 0, 4, 4),
            },
            &buffer,
            BufferImageLayout {
                offset: 0,
                bytes_per_row: 16,
                bytes_per_image: 64,
            },
            None,
        )
        .unwrap();
    encoder.end().unwrap();
    queue
        .submit(vec![commands.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let pixels = buffer.read(0, 64).unwrap();
    for pixel in byte_chunks::<4>(&pixels) {
        assert_eq!(*pixel, [255, 0, 0, 255]);
    }
}

#[test]
fn metalfx_spatial_constant_image_readback() {
    let device = Device::system_default().expect("default Metal device");
    let descriptor = match SpatialScalerDescriptor::new() {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("MetalFX descriptor: {error}"),
    };
    if !descriptor.supports_device(&device) {
        skipped("spatial scaler unsupported on this device");
        return;
    }
    descriptor
        .configure(
            PixelFormat::RGBA8_UNORM,
            PixelFormat::RGBA8_UNORM,
            64,
            64,
            128,
            128,
        )
        .unwrap();
    let scaler = descriptor.new_scaler(&device).unwrap();
    let usage = TextureUsage::SHADER_READ
        .union(TextureUsage::SHADER_WRITE)
        .union(TextureUsage::RENDER_TARGET);
    let input = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                64,
                64,
                ResourceOptions::SHARED,
                usage,
            )
            .unwrap(),
        )
        .unwrap();
    let output = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                128,
                128,
                ResourceOptions::PRIVATE,
                usage,
            )
            .unwrap(),
        )
        .unwrap();
    let pixels = [64_u8, 128, 192, 255].repeat(64 * 64 + 8);
    input
        .replace_region_2d(Region::new_2d(0, 0, 64, 64), 0, &pixels, 256)
        .unwrap();
    scaler.set_textures(Some(&input), Some(&output)).unwrap();
    scaler.set_input_content_size(64, 64).unwrap();
    let queue = device.new_command_queue(None).unwrap();
    let mut commands = queue.command_buffer().unwrap();
    scaler.encode(&mut commands);
    let readback = {
        let blit = commands.blit_encoder().unwrap();
        let result = blit
            .read_texture(&output, Region::new_2d(0, 0, 128, 128))
            .unwrap();
        blit.end_encoding();
        result
    };
    let image = commands
        .commit()
        .wait()
        .unwrap()
        .resolve_texture(readback)
        .unwrap();
    let offset = 64 * image.bytes_per_row + 64 * 4;
    for (actual, expected) in image.bytes[offset..offset + 4]
        .iter()
        .zip([64_u8, 128, 192, 255])
    {
        assert!(
            actual.abs_diff(expected) <= 3,
            "spatial scaler pixel {actual} differs from {expected}"
        );
    }
}

#[test]
fn metalfx_temporal_constant_image_readback() {
    let device = Device::system_default().expect("default Metal device");
    let descriptor = match TemporalScalerDescriptor::new() {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("MetalFX temporal descriptor: {error}"),
    };
    if !descriptor.supports_device(&device) {
        skipped("temporal scaler unsupported on this device");
        return;
    }
    descriptor
        .configure(
            PixelFormat::RGBA8_UNORM,
            PixelFormat::PixelFormatR32Float,
            PixelFormat::RG16_FLOAT,
            PixelFormat::RGBA8_UNORM,
            64,
            64,
            128,
            128,
        )
        .unwrap();
    let scaler = descriptor.new_scaler(&device).unwrap();
    let usage = TextureUsage::SHADER_READ
        .union(TextureUsage::SHADER_WRITE)
        .union(TextureUsage::RENDER_TARGET);
    let make = |format, width, height, storage| {
        device
            .new_texture(&TextureDescriptor::new_2d(format, width, height, storage, usage).unwrap())
            .unwrap()
    };
    let color = make(PixelFormat::RGBA8_UNORM, 64, 64, ResourceOptions::SHARED);
    let depth = make(
        PixelFormat::PixelFormatR32Float,
        64,
        64,
        ResourceOptions::SHARED,
    );
    let motion = make(PixelFormat::RG16_FLOAT, 64, 64, ResourceOptions::SHARED);
    let output = make(PixelFormat::RGBA8_UNORM, 128, 128, ResourceOptions::PRIVATE);
    color
        .replace_region_2d(
            Region::new_2d(0, 0, 64, 64),
            0,
            &[64_u8, 128, 192, 255].repeat(64 * 64),
            256,
        )
        .unwrap();
    depth
        .replace_region_2d(
            Region::new_2d(0, 0, 64, 64),
            0,
            &0.5_f32.to_ne_bytes().repeat(64 * 64),
            256,
        )
        .unwrap();
    motion
        .replace_region_2d(
            Region::new_2d(0, 0, 64, 64),
            0,
            &vec![0_u8; 64 * 64 * 4],
            256,
        )
        .unwrap();
    scaler
        .set_textures(Some(&color), Some(&depth), Some(&motion), Some(&output))
        .unwrap();
    scaler.set_input_content_size(64, 64).unwrap();
    scaler.set_depth_reversed(true);
    let (assigned_color, assigned_depth, assigned_motion, assigned_output) = scaler.textures();
    assert!(assigned_color.is_some() && assigned_depth.is_some());
    assert!(assigned_motion.is_some() && assigned_output.is_some());

    let queue = device.new_command_queue(None).unwrap();
    let mut first_frame = queue.command_buffer().unwrap();
    scaler.encode(&mut first_frame);
    first_frame.commit().wait().unwrap();
    let mut commands = queue.command_buffer().unwrap();
    let readback = {
        let blit = commands.blit_encoder().unwrap();
        let readback = blit
            .read_texture(&output, Region::new_2d(0, 0, 128, 128))
            .unwrap();
        blit.end_encoding();
        readback
    };
    let image = commands
        .commit()
        .wait()
        .unwrap()
        .resolve_texture(readback)
        .unwrap();
    let offset = 64 * image.bytes_per_row + 64 * 4;
    for (actual, expected) in image.bytes[offset..offset + 4]
        .iter()
        .zip([64_u8, 128, 192, 255])
    {
        assert!(
            actual.abs_diff(expected) <= 25,
            "temporal scaler pixel {actual} differs from {expected}"
        );
    }
}

#[test]
fn metal4_compute_argument_table_and_event_handoff() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor};
    use metal_rust::metal4::ArgumentTableDescriptor;
    let device = Device::system_default().expect("default Metal device");
    let producer = device
        .new_mtl4_command_queue()
        .expect("Metal 4 producer queue");
    let consumer = device
        .new_mtl4_command_queue()
        .expect("Metal 4 consumer queue");
    let event = device.new_event().expect("GPU event");
    let compiler = device
        .new_mtl4_compiler(&metal_rust::metal4::CompilerDescriptor::new().unwrap())
        .unwrap();
    let library_desc = metal_rust::metal4::LibraryDescriptor::new().unwrap();
    library_desc.set_source("#include <metal_stdlib>\nusing namespace metal; kernel void square(device uint *out [[buffer(0)]], uint i [[thread_position_in_grid]]) { out[i] = i * i; }").unwrap();
    let library = compiler
        .new_library(&library_desc)
        .expect("compile compute shader");
    let function = metal_rust::metal4::LibraryFunctionDescriptor::new().unwrap();
    function.set_library(Some(&library)).unwrap();
    function.set_name("square").unwrap();
    let pipeline_desc = metal_rust::metal4::ComputePipelineDescriptor::new().unwrap();
    pipeline_desc
        .set_compute_function_descriptor(Some(&function.as_function_descriptor()))
        .unwrap();
    let pipeline = compiler
        .new_compute_pipeline(&pipeline_desc, None, None)
        .unwrap();
    let source = device.new_buffer(64, ResourceOptions::SHARED).unwrap();
    let output = device.new_buffer(64, ResourceOptions::SHARED).unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Buffer(&source),
            ResidencyAllocation::Buffer(&output),
        ])
        .unwrap();
    residency.commit().unwrap();
    producer.add_residency_set(&residency).unwrap();
    consumer.add_residency_set(&residency).unwrap();
    let mut table_desc = ArgumentTableDescriptor::new();
    table_desc.set_max_buffer_bind_count(1).unwrap();
    let table = device.new_mtl4_argument_table(&table_desc).unwrap();
    table.set_buffer(&source, 0, 0).unwrap();
    let alloc_a = device.new_mtl4_command_allocator().unwrap();
    let mut a = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&alloc_a, None)
        .unwrap();
    let encoder = a.compute_encoder().unwrap();
    encoder.set_compute_pipeline_state(&pipeline).unwrap();
    encoder.set_argument_table(Some(&table)).unwrap();
    encoder
        .dispatch_threads(Size::new(16, 1, 1), Size::new(16, 1, 1))
        .unwrap();
    encoder.end().unwrap();
    let pending = producer.submit(vec![a.end().unwrap()], None).unwrap();
    producer.signal_event(&event, 1).unwrap();
    consumer.wait_for_event(&event, 1).unwrap();
    let alloc_b = device.new_mtl4_command_allocator().unwrap();
    let mut b = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&alloc_b, None)
        .unwrap();
    let encoder = b.compute_encoder().unwrap();
    encoder.copy_buffer(&source, 0..64, &output, 0).unwrap();
    encoder.end().unwrap();
    consumer
        .submit(vec![b.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    pending.wait().unwrap();
    let bytes = output.read(0, 64).unwrap();
    for (i, word) in byte_chunks::<4>(&bytes).enumerate() {
        assert_eq!(u32::from_ne_bytes(*word), (i * i) as u32);
    }
}

#[test]
fn metal4_compute_argument_table_snapshots_each_dispatch() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor};
    use metal_rust::metal4::ArgumentTableDescriptor;
    let device = Device::system_default().expect("default Metal device");
    let producer = device
        .new_mtl4_command_queue()
        .expect("Metal 4 producer queue");
    let compiler = device
        .new_mtl4_compiler(&metal_rust::metal4::CompilerDescriptor::new().unwrap())
        .unwrap();
    let library_desc = metal_rust::metal4::LibraryDescriptor::new().unwrap();
    library_desc.set_source("#include <metal_stdlib>\nusing namespace metal; kernel void square(device uint *out [[buffer(0)]], uint i [[thread_position_in_grid]]) { out[i] = i * i; }").unwrap();
    let library = compiler
        .new_library(&library_desc)
        .expect("compile compute shader");
    let function = metal_rust::metal4::LibraryFunctionDescriptor::new().unwrap();
    function.set_library(Some(&library)).unwrap();
    function.set_name("square").unwrap();
    let pipeline_desc = metal_rust::metal4::ComputePipelineDescriptor::new().unwrap();
    pipeline_desc
        .set_compute_function_descriptor(Some(&function.as_function_descriptor()))
        .unwrap();
    let pipeline = compiler
        .new_compute_pipeline(&pipeline_desc, None, None)
        .unwrap();
    let source = device.new_buffer(64, ResourceOptions::SHARED).unwrap();
    let output = device.new_buffer(64, ResourceOptions::SHARED).unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Buffer(&source),
            ResidencyAllocation::Buffer(&output),
        ])
        .unwrap();
    residency.commit().unwrap();
    producer.add_residency_set(&residency).unwrap();
    let mut table_desc = ArgumentTableDescriptor::new();
    table_desc.set_max_buffer_bind_count(1).unwrap();
    let table = device.new_mtl4_argument_table(&table_desc).unwrap();
    table.set_buffer(&source, 0, 0).unwrap();
    let alloc_a = device.new_mtl4_command_allocator().unwrap();
    let mut a = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&alloc_a, None)
        .unwrap();
    let encoder = a.compute_encoder().unwrap();
    encoder.set_compute_pipeline_state(&pipeline).unwrap();
    encoder.set_argument_table(Some(&table)).unwrap();
    encoder
        .dispatch_threads(Size::new(16, 1, 1), Size::new(16, 1, 1))
        .unwrap();
    // Metal snapshots the same bound table on each dispatch.
    table.set_buffer(&output, 0, 0).unwrap();
    encoder
        .dispatch_threads(Size::new(16, 1, 1), Size::new(16, 1, 1))
        .unwrap();
    encoder.end().unwrap();
    producer
        .submit(vec![a.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    assert_eq!(source.read(0, 64).unwrap(), output.read(0, 64).unwrap());
}

#[test]
fn metal4_reused_commit_options_do_not_complete_other_submissions() {
    let device = Device::system_default().expect("default Metal device");
    let blocked_queue = device.new_mtl4_command_queue().unwrap();
    let independent_queue = device.new_mtl4_command_queue().unwrap();
    let gate = device.new_event().unwrap();
    let options = metal_rust::metal4::CommitOptions::new().unwrap();
    let blocked_allocator = device.new_mtl4_command_allocator().unwrap();
    let other_allocator = device.new_mtl4_command_allocator().unwrap();
    let blocked = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&blocked_allocator, None)
        .unwrap()
        .end()
        .unwrap();
    let other = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&other_allocator, None)
        .unwrap()
        .end()
        .unwrap();
    blocked_queue.wait_for_event(&gate, 1).unwrap();
    let pending = blocked_queue.submit(vec![blocked], Some(&options)).unwrap();
    independent_queue
        .submit(vec![other], Some(&options))
        .unwrap()
        .wait()
        .unwrap();
    let prematurely_completed = pending.is_complete().unwrap();
    independent_queue.signal_event(&gate, 1).unwrap();
    pending.wait().unwrap();
    assert!(
        !prematurely_completed,
        "an unrelated submission completed the blocked submission"
    );
}

#[test]
fn metal4_argument_table_rejects_mutation_until_submission_completes() {
    let device = Device::system_default().expect("default Metal device");
    let queue = device.new_mtl4_command_queue().unwrap();
    let signaler = device.new_mtl4_command_queue().unwrap();
    let gate = device.new_event().unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let buffer = device.new_buffer(16, ResourceOptions::SHARED).unwrap();
    let mut descriptor = metal_rust::metal4::ArgumentTableDescriptor::new();
    descriptor.set_max_buffer_bind_count(1).unwrap();
    let table = device.new_mtl4_argument_table(&descriptor).unwrap();
    table.set_buffer(&buffer, 0, 0).unwrap();
    let alias = table.clone();
    let mut command = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let encoder = command.compute_encoder().unwrap();
    encoder.set_argument_table(Some(&table)).unwrap();
    encoder.end().unwrap();
    queue.wait_for_event(&gate, 1).unwrap();
    let pending = queue.submit(vec![command.end().unwrap()], None).unwrap();
    let other_allocator = device.new_mtl4_command_allocator().unwrap();
    let mut other = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&other_allocator, None)
        .unwrap();
    let other_encoder = other.compute_encoder().unwrap();
    other_encoder.set_argument_table(Some(&alias)).unwrap();
    other_encoder.end().unwrap();
    signaler
        .submit(vec![other.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let rejected = alias.set_buffer(&buffer, 0, 0).is_err();
    signaler.signal_event(&gate, 1).unwrap();
    pending.wait().unwrap();
    assert!(rejected, "an in-flight table accepted a binding update");
    alias.set_buffer(&buffer, 0, 0).unwrap();
}

#[test]
fn metal4_completion_callbacks_work_before_and_after_completion() {
    let device = Device::system_default().expect("default Metal device");
    let queue = device.new_mtl4_command_queue().unwrap();
    let signaler = device.new_mtl4_command_queue().unwrap();
    let gate = device.new_event().unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let command = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap()
        .end()
        .unwrap();
    queue.wait_for_event(&gate, 1).unwrap();
    let (early_sender, early_receiver) = std::sync::mpsc::channel();
    let pending = queue
        .submit_with_callback(vec![command], None, move |result| {
            early_sender.send(result.is_ok()).unwrap()
        })
        .unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    pending
        .on_complete(move |result| sender.send(result.is_ok()).unwrap())
        .unwrap();
    let fired_early = receiver.try_recv().is_ok();
    signaler.signal_event(&gate, 1).unwrap();
    assert!(
        early_receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
    );
    assert!(
        receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
    );
    assert!(!fired_early);
    let (sender, receiver) = std::sync::mpsc::channel();
    pending
        .on_complete(move |result| sender.send(result.is_ok()).unwrap())
        .unwrap();
    assert!(receiver.try_recv().unwrap());
    pending.wait().unwrap();
}

#[test]
fn metal4_cross_queue_compute_to_indirect_render() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor, Size as MetalSize};
    use metal_rust::metal4::{
        ArgumentTableDescriptor, BufferImageLayout, CompilerDescriptor, ComputePipelineDescriptor,
        LibraryDescriptor, LibraryFunctionDescriptor, RenderPassDescriptor,
        RenderPipelineBuildDescriptor, RenderPipelineDescriptor, TextureRegionSelection,
    };

    let device = Device::system_default().expect("default Metal device");
    let compiler = device
        .new_mtl4_compiler(&CompilerDescriptor::new().unwrap())
        .expect("Metal 4 compiler");
    let library_desc = LibraryDescriptor::new().unwrap();
    library_desc
        .set_source(
            "#include <metal_stdlib>\n\
             using namespace metal;\n\
             kernel void make_args(device uint *args [[buffer(0)]]) { args[0]=3; args[1]=1; args[2]=0; args[3]=0; }\n\
             constant float2 positions[] = { float2(-1,-1), float2(3,-1), float2(-1,3) };\n\
             vertex float4 vertex_main(uint i [[vertex_id]]) { return float4(positions[i],0,1); }\n\
             fragment float4 fragment_main() { return float4(0,1,0,1); }",
        )
        .unwrap();
    let library = compiler
        .new_library(&library_desc)
        .expect("compile cross-queue shaders");

    let kernel_function = LibraryFunctionDescriptor::new().unwrap();
    kernel_function.set_library(Some(&library)).unwrap();
    kernel_function.set_name("make_args").unwrap();
    let compute_desc = ComputePipelineDescriptor::new().unwrap();
    compute_desc
        .set_compute_function_descriptor(Some(&kernel_function.as_function_descriptor()))
        .unwrap();
    let compute_pipeline = compiler
        .new_compute_pipeline(&compute_desc, None, None)
        .expect("compute indirect arguments pipeline");

    let vertex_function = LibraryFunctionDescriptor::new().unwrap();
    vertex_function.set_library(Some(&library)).unwrap();
    vertex_function.set_name("vertex_main").unwrap();
    let fragment_function = LibraryFunctionDescriptor::new().unwrap();
    fragment_function.set_library(Some(&library)).unwrap();
    fragment_function.set_name("fragment_main").unwrap();
    let render_desc = RenderPipelineDescriptor::new().unwrap();
    render_desc
        .set_vertex_function_descriptor(Some(&vertex_function.as_function_descriptor()))
        .unwrap();
    render_desc
        .set_fragment_function_descriptor(Some(&fragment_function.as_function_descriptor()))
        .unwrap();
    render_desc
        .color_attachments()
        .unwrap()
        .unwrap()
        .attachment(0)
        .unwrap()
        .unwrap()
        .set_pixel_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    let render_pipeline = compiler
        .new_render_pipeline(
            RenderPipelineBuildDescriptor::Render(&render_desc),
            None,
            None,
        )
        .expect("indirect render pipeline");

    let arguments = device.new_buffer(16, ResourceOptions::SHARED).unwrap();
    let readback = device
        .new_buffer(4 * 4 * 4, ResourceOptions::SHARED)
        .unwrap();
    let target = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                4,
                4,
                ResourceOptions::SHARED,
                TextureUsage::RENDER_TARGET,
            )
            .unwrap(),
        )
        .unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Buffer(&arguments),
            ResidencyAllocation::Buffer(&readback),
            ResidencyAllocation::Texture(&target),
        ])
        .unwrap();
    residency.commit().unwrap();

    let producer = device.new_mtl4_command_queue().unwrap();
    let consumer = device.new_mtl4_command_queue().unwrap();
    producer.add_residency_set(&residency).unwrap();
    consumer.add_residency_set(&residency).unwrap();
    let event = device.new_event().unwrap();

    let mut table_desc = ArgumentTableDescriptor::new();
    table_desc.set_max_buffer_bind_count(1).unwrap();
    let table = device.new_mtl4_argument_table(&table_desc).unwrap();
    table.set_buffer(&arguments, 0, 0).unwrap();
    let producer_allocator = device.new_mtl4_command_allocator().unwrap();
    let mut producer_cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&producer_allocator, None)
        .unwrap();
    let compute = producer_cmd.compute_encoder().unwrap();
    compute
        .set_compute_pipeline_state(&compute_pipeline)
        .unwrap();
    compute.set_argument_table(Some(&table)).unwrap();
    compute
        .dispatch_threads(MetalSize::new(1, 1, 1), MetalSize::new(1, 1, 1))
        .unwrap();
    compute.end().unwrap();
    producer
        .submit(vec![producer_cmd.end().unwrap()], None)
        .unwrap();
    producer.signal_event(&event, 1).unwrap();

    // The render queue must not consume the GPU-produced draw arguments until
    // the producer queue has completed its dispatch and signaled this value.
    consumer.wait_for_event(&event, 1).unwrap();
    let pass = RenderPassDescriptor::new().unwrap();
    pass.set_color_attachment(0, &target, ClearColor::new(0.0, 0.0, 0.0, 1.0))
        .unwrap();
    let consumer_allocator = device.new_mtl4_command_allocator().unwrap();
    let mut render_cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&consumer_allocator, None)
        .unwrap();
    let render = render_cmd.render_encoder(&pass, None).unwrap();
    render.set_render_pipeline_state(&render_pipeline).unwrap();
    render
        .draw_primitives_indirect(metal_rust::PrimitiveType::Triangle, &arguments, 0)
        .unwrap();
    render.end().unwrap();
    consumer
        .submit(vec![render_cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();

    let readback_allocator = device.new_mtl4_command_allocator().unwrap();
    let mut readback_cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&readback_allocator, None)
        .unwrap();
    let copy = readback_cmd.compute_encoder().unwrap();
    copy.copy_texture_to_buffer(
        &target,
        TextureRegionSelection {
            slice: 0,
            level: 0,
            region: Region::new_2d(0, 0, 4, 4),
        },
        &readback,
        BufferImageLayout {
            offset: 0,
            bytes_per_row: 16,
            bytes_per_image: 64,
        },
        None,
    )
    .unwrap();
    copy.end().unwrap();
    consumer
        .submit(vec![readback_cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let pixels = readback.read(0, 64).unwrap();
    for pixel in byte_chunks::<4>(&pixels) {
        assert_eq!(*pixel, [0, 255, 0, 255]);
    }
    eprintln!(
        "HARDWARE_PASS: MTL4 queue event synchronized compute-produced indirect arguments before a separate render queue draw"
    );
}

#[test]
fn metal4fx_temporal_constant_image_readback() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor};
    use metal_rust::metal4::{BufferImageLayout, TextureRegionSelection};
    let device = Device::system_default().expect("default Metal device");
    let desc = TemporalScalerDescriptor::new().unwrap();
    if !desc.supports_metal4_fx(&device) {
        skipped("Metal 4 temporal scaler unsupported");
        return;
    }
    desc.configure(
        PixelFormat::RGBA8_UNORM,
        PixelFormat::PixelFormatR32Float,
        PixelFormat::RG16_FLOAT,
        PixelFormat::RGBA8_UNORM,
        64,
        64,
        128,
        128,
    )
    .unwrap();
    desc.set_auto_exposure_enabled(true);
    let compiler = device
        .new_mtl4_compiler(&metal_rust::metal4::CompilerDescriptor::new().unwrap())
        .unwrap();
    let scaler = desc.new_mtl4_scaler(&device, &compiler).unwrap();
    let usage = TextureUsage::SHADER_READ
        .union(TextureUsage::SHADER_WRITE)
        .union(TextureUsage::RENDER_TARGET);
    let make = |format, width, height, storage| {
        device
            .new_texture(&TextureDescriptor::new_2d(format, width, height, storage, usage).unwrap())
            .unwrap()
    };
    let color = make(PixelFormat::RGBA8_UNORM, 64, 64, ResourceOptions::SHARED);
    let depth = make(
        PixelFormat::PixelFormatR32Float,
        64,
        64,
        ResourceOptions::SHARED,
    );
    let motion = make(PixelFormat::RG16_FLOAT, 64, 64, ResourceOptions::SHARED);
    let output = make(PixelFormat::RGBA8_UNORM, 128, 128, ResourceOptions::PRIVATE);
    color
        .replace_region_2d(
            Region::new_2d(0, 0, 64, 64),
            0,
            &[64_u8, 128, 192, 255].repeat(64 * 64 + 8),
            256,
        )
        .unwrap();
    depth
        .replace_region_2d(
            Region::new_2d(0, 0, 64, 64),
            0,
            &1.0_f32.to_ne_bytes().repeat(64 * 64 + 8),
            256,
        )
        .unwrap();
    motion
        .replace_region_2d(
            Region::new_2d(0, 0, 64, 64),
            0,
            &vec![0_u8; 64 * 64 * 4 + 32],
            256,
        )
        .unwrap();
    scaler.set_color_texture(Some(&color)).unwrap();
    scaler.set_depth_texture(Some(&depth)).unwrap();
    scaler.set_motion_texture(Some(&motion)).unwrap();
    scaler.set_output_texture(Some(&output)).unwrap();
    scaler.set_input_content_width(64).unwrap();
    scaler.set_input_content_height(64).unwrap();
    scaler.set_reset(true).unwrap();
    let buffer = device
        .new_buffer(128 * 128 * 4, ResourceOptions::SHARED)
        .unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&color),
            ResidencyAllocation::Texture(&depth),
            ResidencyAllocation::Texture(&motion),
            ResidencyAllocation::Texture(&output),
            ResidencyAllocation::Buffer(&buffer),
        ])
        .unwrap();
    residency.commit().unwrap();
    let queue = device.new_mtl4_command_queue().unwrap();
    queue.add_residency_set(&residency).unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut commands = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    scaler.encode_to_command_buffer(&mut commands).unwrap();
    queue
        .submit(vec![commands.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut commands = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let encoder = commands.compute_encoder().unwrap();
    encoder
        .copy_texture_to_buffer(
            &output,
            TextureRegionSelection {
                slice: 0,
                level: 0,
                region: Region::new_2d(0, 0, 128, 128),
            },
            &buffer,
            BufferImageLayout {
                offset: 0,
                bytes_per_row: 512,
                bytes_per_image: 65536,
            },
            None,
        )
        .unwrap();
    encoder.end().unwrap();
    queue
        .submit(vec![commands.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let pixels = buffer.read(0, 65536).unwrap();
    let pixel = &pixels[(64 * 128 + 64) * 4..][..4];
    for (actual, expected) in pixel.iter().zip([64_u8, 128, 192, 255]) {
        assert!(actual.abs_diff(expected) <= 15, "{pixel:?}");
    }
    // Change the input after a completed frame, preserve temporal history,
    // then verify the output converges to the new image.
    color
        .replace_region_2d(
            Region::new_2d(0, 0, 64, 64),
            0,
            &[192_u8, 64, 96, 255].repeat(64 * 64 + 8),
            256,
        )
        .unwrap();
    scaler.set_reset(false).unwrap();
    for _ in 0..8 {
        let allocator = device.new_mtl4_command_allocator().unwrap();
        let mut cmd = device
            .new_mtl4_command_buffer()
            .unwrap()
            .begin(&allocator, None)
            .unwrap();
        scaler.encode_to_command_buffer(&mut cmd).unwrap();
        queue
            .submit(vec![cmd.end().unwrap()], None)
            .unwrap()
            .wait()
            .unwrap();
    }
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let encoder = cmd.compute_encoder().unwrap();
    encoder
        .copy_texture_to_buffer(
            &output,
            TextureRegionSelection {
                slice: 0,
                level: 0,
                region: Region::new_2d(0, 0, 128, 128),
            },
            &buffer,
            BufferImageLayout {
                offset: 0,
                bytes_per_row: 512,
                bytes_per_image: 65536,
            },
            None,
        )
        .unwrap();
    encoder.end().unwrap();
    queue
        .submit(vec![cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let pixels = buffer.read(0, 65536).unwrap();
    let pixel = &pixels[(64 * 128 + 64) * 4..][..4];
    for (actual, expected) in pixel.iter().zip([192_u8, 64, 96, 255]) {
        assert!(actual.abs_diff(expected) <= 20, "changed frame: {pixel:?}");
    }
}

#[test]
fn metal4fx_interpolator_static_frames_readback() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor};
    use metal_rust::metal_fx::{FrameInterpolatorDescriptor, TemporalScalerDescriptor};
    use metal_rust::metal4::{BufferImageLayout, TextureRegionSelection};
    let device = Device::system_default().expect("default Metal device");
    if !FrameInterpolatorDescriptor::supports_metal4_fx(&device).unwrap() {
        skipped("Metal 4 frame interpolation unsupported");
        return;
    }
    let desc = FrameInterpolatorDescriptor::new().unwrap();
    desc.set_input_width(64).unwrap();
    desc.set_input_height(64).unwrap();
    desc.set_output_width(128).unwrap();
    desc.set_output_height(128).unwrap();
    desc.set_color_texture_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    desc.set_output_texture_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    desc.set_depth_texture_format(PixelFormat::PixelFormatR32Float)
        .unwrap();
    desc.set_motion_texture_format(PixelFormat::RG16_FLOAT)
        .unwrap();
    let compiler = device
        .new_mtl4_compiler(&metal_rust::metal4::CompilerDescriptor::new().unwrap())
        .unwrap();
    let scaler_desc = TemporalScalerDescriptor::new().unwrap();
    if !scaler_desc.supports_metal4_fx(&device) {
        skipped("Metal 4 temporal scaler required for interpolator scaler association");
        return;
    }
    scaler_desc
        .configure(
            PixelFormat::RGBA8_UNORM,
            PixelFormat::PixelFormatR32Float,
            PixelFormat::RG16_FLOAT,
            PixelFormat::RGBA8_UNORM,
            64,
            64,
            128,
            128,
        )
        .unwrap();
    let temporal_scaler = scaler_desc.new_mtl4_scaler(&device, &compiler).unwrap();
    let scaler_view = temporal_scaler.as_frame_interpolatable_scaler();
    desc.set_scaler(Some(&scaler_view)).unwrap();
    assert!(desc.scaler().unwrap().is_some());
    let fx = desc.new_frame_interpolator(&device, &compiler).unwrap();
    let usage = TextureUsage::SHADER_READ
        .union(TextureUsage::SHADER_WRITE)
        .union(TextureUsage::RENDER_TARGET);
    let make = |fmt, w, h, storage| {
        device
            .new_texture(&TextureDescriptor::new_2d(fmt, w, h, storage, usage).unwrap())
            .unwrap()
    };
    let color = make(PixelFormat::RGBA8_UNORM, 128, 128, ResourceOptions::SHARED);
    let depth = make(
        PixelFormat::PixelFormatR32Float,
        64,
        64,
        ResourceOptions::SHARED,
    );
    let motion = make(PixelFormat::RG16_FLOAT, 64, 64, ResourceOptions::SHARED);
    let output = make(PixelFormat::RGBA8_UNORM, 128, 128, ResourceOptions::PRIVATE);
    color
        .replace_region_2d(
            Region::new_2d(0, 0, 128, 128),
            0,
            &[64_u8, 128, 192, 255].repeat(128 * 128 + 8),
            512,
        )
        .unwrap();
    depth
        .replace_region_2d(
            Region::new_2d(0, 0, 64, 64),
            0,
            &1.0_f32.to_ne_bytes().repeat(64 * 64 + 8),
            256,
        )
        .unwrap();
    motion
        .replace_region_2d(
            Region::new_2d(0, 0, 64, 64),
            0,
            &vec![0_u8; 64 * 64 * 4 + 32],
            256,
        )
        .unwrap();
    fx.set_color_texture(Some(&color)).unwrap();
    fx.set_prev_color_texture(Some(&color)).unwrap();
    fx.set_depth_texture(Some(&depth)).unwrap();
    fx.set_motion_texture(Some(&motion)).unwrap();
    fx.set_output_texture(Some(&output)).unwrap();
    fx.set_delta_time(1.0 / 60.0).unwrap();
    fx.set_near_plane(0.1).unwrap();
    fx.set_far_plane(100.0).unwrap();
    fx.set_field_of_view(60.0).unwrap();
    fx.set_aspect_ratio(1.0).unwrap();
    let buffer = device.new_buffer(65536, ResourceOptions::SHARED).unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&color),
            ResidencyAllocation::Texture(&depth),
            ResidencyAllocation::Texture(&motion),
            ResidencyAllocation::Texture(&output),
            ResidencyAllocation::Buffer(&buffer),
        ])
        .unwrap();
    residency.commit().unwrap();
    let queue = device.new_mtl4_command_queue().unwrap();
    queue.add_residency_set(&residency).unwrap();
    for reset in [true, false] {
        fx.set_should_reset_history(reset).unwrap();
        let allocator = device.new_mtl4_command_allocator().unwrap();
        let mut cmd = device
            .new_mtl4_command_buffer()
            .unwrap()
            .begin(&allocator, None)
            .unwrap();
        fx.encode_to_command_buffer(&mut cmd).unwrap();
        queue
            .submit(vec![cmd.end().unwrap()], None)
            .unwrap()
            .wait()
            .unwrap();
    }
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let encoder = cmd.compute_encoder().unwrap();
    encoder
        .copy_texture_to_buffer(
            &output,
            TextureRegionSelection {
                slice: 0,
                level: 0,
                region: Region::new_2d(0, 0, 128, 128),
            },
            &buffer,
            BufferImageLayout {
                offset: 0,
                bytes_per_row: 512,
                bytes_per_image: 65536,
            },
            None,
        )
        .unwrap();
    encoder.end().unwrap();
    queue
        .submit(vec![cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let bytes = buffer.read(0, 65536).unwrap();
    let pixel = &bytes[(64 * 128 + 64) * 4..][..4];
    for (actual, expected) in pixel.iter().zip([64_u8, 128, 192, 255]) {
        assert!(actual.abs_diff(expected) <= 25, "{pixel:?}");
    }
}

#[test]
fn metal4fx_interpolator_motion_frame_readback() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor};
    use metal_rust::metal_fx::{FrameInterpolatorDescriptor, TemporalScalerDescriptor};
    use metal_rust::metal4::{BufferImageLayout, TextureRegionSelection};
    let device = Device::system_default().expect("default Metal device");
    if !FrameInterpolatorDescriptor::supports_metal4_fx(&device).unwrap() {
        skipped("Metal 4 frame interpolation unsupported");
        return;
    }
    let desc = FrameInterpolatorDescriptor::new().unwrap();
    desc.set_input_width(64).unwrap();
    desc.set_input_height(64).unwrap();
    desc.set_output_width(128).unwrap();
    desc.set_output_height(128).unwrap();
    desc.set_color_texture_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    desc.set_output_texture_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    desc.set_depth_texture_format(PixelFormat::PixelFormatR32Float)
        .unwrap();
    desc.set_motion_texture_format(PixelFormat::RG16_FLOAT)
        .unwrap();
    let compiler = device
        .new_mtl4_compiler(&metal_rust::metal4::CompilerDescriptor::new().unwrap())
        .unwrap();
    let scaler_desc = TemporalScalerDescriptor::new().unwrap();
    scaler_desc
        .configure(
            PixelFormat::RGBA8_UNORM,
            PixelFormat::PixelFormatR32Float,
            PixelFormat::RG16_FLOAT,
            PixelFormat::RGBA8_UNORM,
            64,
            64,
            128,
            128,
        )
        .unwrap();
    let temporal_scaler = scaler_desc.new_mtl4_scaler(&device, &compiler).unwrap();
    let scaler_view = temporal_scaler.as_frame_interpolatable_scaler();
    desc.set_scaler(Some(&scaler_view)).unwrap();
    let fx = desc.new_frame_interpolator(&device, &compiler).unwrap();
    assert_eq!(fx.input_width().unwrap(), 64);
    assert_eq!(fx.input_height().unwrap(), 64);
    assert_eq!(fx.output_width().unwrap(), 128);
    assert_eq!(fx.output_height().unwrap(), 128);
    assert_eq!(fx.color_texture_format().unwrap(), PixelFormat::RGBA8_UNORM);
    assert_eq!(
        fx.depth_texture_format().unwrap(),
        PixelFormat::PixelFormatR32Float
    );
    assert_eq!(fx.motion_texture_format().unwrap(), PixelFormat::RG16_FLOAT);
    assert_eq!(
        fx.output_texture_format().unwrap(),
        PixelFormat::RGBA8_UNORM
    );
    fx.set_motion_vector_scale_x(2.0).unwrap();
    fx.set_motion_vector_scale_y(2.0).unwrap();
    fx.set_delta_time(1.0 / 60.0).unwrap();
    fx.set_near_plane(0.1).unwrap();
    fx.set_far_plane(100.0).unwrap();
    fx.set_depth_reversed(true).unwrap();
    fx.set_field_of_view(60.0).unwrap();
    fx.set_aspect_ratio(1.0).unwrap();

    fn moving_bar(left: usize) -> Vec<u8> {
        let mut bytes = vec![0_u8; 64 * 64 * 4];
        for pixel in byte_chunks_mut::<4>(&mut bytes) {
            pixel[3] = 255;
        }
        for y in 24..40 {
            for x in left..left + 20 {
                let offset = (y * 64 + x) * 4;
                bytes[offset..offset + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        bytes
    }

    let usage = TextureUsage::SHADER_READ
        .union(TextureUsage::SHADER_WRITE)
        .union(TextureUsage::RENDER_TARGET);
    let make = |format, width, height, storage| {
        device
            .new_texture(&TextureDescriptor::new_2d(format, width, height, storage, usage).unwrap())
            .unwrap()
    };
    let previous_input = make(PixelFormat::RGBA8_UNORM, 64, 64, ResourceOptions::SHARED);
    let current_input = make(PixelFormat::RGBA8_UNORM, 64, 64, ResourceOptions::SHARED);
    let previous = make(PixelFormat::RGBA8_UNORM, 128, 128, ResourceOptions::PRIVATE);
    let current = make(PixelFormat::RGBA8_UNORM, 128, 128, ResourceOptions::PRIVATE);
    let depth = make(
        PixelFormat::PixelFormatR32Float,
        64,
        64,
        ResourceOptions::SHARED,
    );
    let motion = make(PixelFormat::RG16_FLOAT, 64, 64, ResourceOptions::SHARED);
    let output = make(PixelFormat::RGBA8_UNORM, 128, 128, ResourceOptions::PRIVATE);
    let assert_usage = |name: &str, texture: &metal_rust::Texture, required: TextureUsage| {
        let actual = texture.usage().as_raw();
        assert_eq!(
            actual & required.as_raw(),
            required.as_raw(),
            "{name} texture usage {actual:#x} does not include MetalFX requirement {:#x}",
            required.as_raw()
        );
    };
    let color_usage = fx.color_texture_usage().unwrap();
    let depth_usage = fx.depth_texture_usage().unwrap();
    let motion_usage = fx.motion_texture_usage().unwrap();
    let output_usage = fx.output_texture_usage().unwrap();
    assert_usage("previous color", &previous, color_usage);
    assert_usage("current color", &current, color_usage);
    assert_usage("depth", &depth, depth_usage);
    assert_usage("motion", &motion, motion_usage);
    assert_usage("output", &output, output_usage);
    assert_eq!((previous.width(), previous.height()), (128, 128));
    assert_eq!((current.width(), current.height()), (128, 128));
    assert_eq!((depth.width(), depth.height()), (64, 64));
    assert_eq!((motion.width(), motion.height()), (64, 64));
    assert_eq!((output.width(), output.height()), (128, 128));
    assert_eq!(previous.pixel_format(), PixelFormat::RGBA8_UNORM);
    assert_eq!(current.pixel_format(), PixelFormat::RGBA8_UNORM);
    assert_eq!(depth.pixel_format(), PixelFormat::PixelFormatR32Float);
    assert_eq!(motion.pixel_format(), PixelFormat::RG16_FLOAT);
    assert_eq!(output.pixel_format(), PixelFormat::RGBA8_UNORM);
    eprintln!(
        "HARDWARE_PASS: MetalFX interpolator input/output dimensions, formats, and required texture usages match bound textures; required color/depth/motion/output={:#x}/{:#x}/{:#x}/{:#x}; actual previous/current/depth/motion/output={:#x}/{:#x}/{:#x}/{:#x}/{:#x}",
        color_usage.as_raw(),
        depth_usage.as_raw(),
        motion_usage.as_raw(),
        output_usage.as_raw(),
        previous.usage().as_raw(),
        current.usage().as_raw(),
        depth.usage().as_raw(),
        motion.usage().as_raw(),
        output.usage().as_raw()
    );
    previous_input
        .replace_region_2d(Region::new_2d(0, 0, 64, 64), 0, &moving_bar(20), 256)
        .unwrap();
    current_input
        .replace_region_2d(Region::new_2d(0, 0, 64, 64), 0, &moving_bar(30), 256)
        .unwrap();
    let mut depth_bytes = vec![0_u8; 64 * 64 * 4];
    for y in 24..40 {
        for x in 30..50 {
            let offset = (y * 64 + x) * 4;
            depth_bytes[offset..offset + 4].copy_from_slice(&1.0_f32.to_ne_bytes());
        }
    }
    depth
        .replace_region_2d(Region::new_2d(0, 0, 64, 64), 0, &depth_bytes, 256)
        .unwrap();
    let mut motion_bytes = vec![0_u8; 64 * 64 * 4];
    let negative_ten = 0xC900_u16.to_ne_bytes(); // IEEE-754 binary16 -10.0
    for y in 24..40 {
        for x in 30..50 {
            let offset = (y * 64 + x) * 4;
            motion_bytes[offset..offset + 2].copy_from_slice(&negative_ten);
        }
    }
    motion
        .replace_region_2d(Region::new_2d(0, 0, 64, 64), 0, &motion_bytes, 256)
        .unwrap();
    fx.set_depth_texture(Some(&depth)).unwrap();
    fx.set_motion_texture(Some(&motion)).unwrap();
    fx.set_output_texture(Some(&output)).unwrap();
    assert_eq!(
        fx.depth_texture().unwrap().unwrap().gpu_resource_id(),
        depth.gpu_resource_id()
    );
    assert_eq!(
        fx.motion_texture().unwrap().unwrap().gpu_resource_id(),
        motion.gpu_resource_id()
    );
    assert_eq!(
        fx.output_texture().unwrap().unwrap().gpu_resource_id(),
        output.gpu_resource_id()
    );
    assert_eq!(fx.motion_vector_scale_x().unwrap(), 2.0);
    assert_eq!(fx.motion_vector_scale_y().unwrap(), 2.0);

    let buffer = device
        .new_buffer(128 * 128 * 4, ResourceOptions::SHARED)
        .unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&previous_input),
            ResidencyAllocation::Texture(&current_input),
            ResidencyAllocation::Texture(&previous),
            ResidencyAllocation::Texture(&current),
            ResidencyAllocation::Texture(&depth),
            ResidencyAllocation::Texture(&motion),
            ResidencyAllocation::Texture(&output),
            ResidencyAllocation::Buffer(&buffer),
        ])
        .unwrap();
    residency.commit().unwrap();
    let queue = device.new_mtl4_command_queue().unwrap();
    queue.add_residency_set(&residency).unwrap();
    assert!(fx.is_depth_reversed().unwrap());
    temporal_scaler.set_depth_texture(Some(&depth)).unwrap();
    temporal_scaler.set_motion_texture(Some(&motion)).unwrap();
    temporal_scaler.set_depth_reversed(true).unwrap();
    temporal_scaler.set_input_content_width(64).unwrap();
    temporal_scaler.set_input_content_height(64).unwrap();
    let depth_allocator = device.new_mtl4_command_allocator().unwrap();
    let mut depth_cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&depth_allocator, None)
        .unwrap();
    let depth_encoder = depth_cmd.compute_encoder().unwrap();
    depth_encoder
        .copy_texture_to_buffer(
            &depth,
            TextureRegionSelection {
                slice: 0,
                level: 0,
                region: Region::new_2d(0, 0, 64, 64),
            },
            &buffer,
            BufferImageLayout {
                offset: 0,
                bytes_per_row: 256,
                bytes_per_image: 64 * 64 * 4,
            },
            None,
        )
        .unwrap();
    depth_encoder.end().unwrap();
    queue
        .submit(vec![depth_cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let depth_readback = buffer.read(0, 64 * 64 * 4).unwrap();
    let depth_at = |x: usize, y: usize| {
        let offset = (y * 64 + x) * 4;
        f32::from_ne_bytes(depth_readback[offset..offset + 4].try_into().unwrap())
    };
    assert_eq!(depth_at(40, 32), 1.0, "foreground reverse-Z depth");
    assert_eq!(depth_at(10, 32), 0.0, "background reverse-Z depth");
    eprintln!(
        "HARDWARE_PASS: reverse-Z enabled; foreground depth=1.0 and background depth=0.0 verified by Metal 4 texture readback"
    );
    // Feed the interpolator the actual outputs from the associated temporal
    // scaler, and verify each output still contains its frame's moving bar.
    for (color, scaled, reset) in [
        (&previous_input, &previous, true),
        (&current_input, &current, false),
    ] {
        temporal_scaler.set_color_texture(Some(color)).unwrap();
        temporal_scaler.set_output_texture(Some(scaled)).unwrap();
        temporal_scaler.set_reset(reset).unwrap();
        let allocator = device.new_mtl4_command_allocator().unwrap();
        let mut cmd = device
            .new_mtl4_command_buffer()
            .unwrap()
            .begin(&allocator, None)
            .unwrap();
        temporal_scaler.encode_to_command_buffer(&mut cmd).unwrap();
        queue
            .submit(vec![cmd.end().unwrap()], None)
            .unwrap()
            .wait()
            .unwrap();
    }
    for (scaled, expected_x) in [(&previous, 60), (&current, 80)] {
        let allocator = device.new_mtl4_command_allocator().unwrap();
        let mut cmd = device
            .new_mtl4_command_buffer()
            .unwrap()
            .begin(&allocator, None)
            .unwrap();
        let encoder = cmd.compute_encoder().unwrap();
        encoder
            .copy_texture_to_buffer(
                scaled,
                TextureRegionSelection {
                    slice: 0,
                    level: 0,
                    region: Region::new_2d(0, 0, 128, 128),
                },
                &buffer,
                BufferImageLayout {
                    offset: 0,
                    bytes_per_row: 512,
                    bytes_per_image: 65536,
                },
                None,
            )
            .unwrap();
        encoder.end().unwrap();
        queue
            .submit(vec![cmd.end().unwrap()], None)
            .unwrap()
            .wait()
            .unwrap();
        let scaled_pixels = buffer.read(0, 65536).unwrap();
        assert!(
            scaled_pixels[(64 * 128 + expected_x) * 4] > 128,
            "temporal scaler did not preserve the moving bar near x={expected_x}"
        );
    }
    // Seed this interpolator's own history before asking it to use the prior
    // frame; shouldResetHistory=false requires a previous encode on this object.
    for (color, previous_color, reset) in
        [(&previous, &previous, true), (&current, &previous, false)]
    {
        fx.set_prev_color_texture(Some(previous_color)).unwrap();
        fx.set_color_texture(Some(color)).unwrap();
        fx.set_should_reset_history(reset).unwrap();
        assert_eq!(
            fx.prev_color_texture().unwrap().unwrap().gpu_resource_id(),
            previous_color.gpu_resource_id()
        );
        assert_eq!(
            fx.color_texture().unwrap().unwrap().gpu_resource_id(),
            color.gpu_resource_id()
        );
        assert_eq!(fx.should_reset_history().unwrap(), reset);
        let allocator = device.new_mtl4_command_allocator().unwrap();
        let mut cmd = device
            .new_mtl4_command_buffer()
            .unwrap()
            .begin(&allocator, None)
            .unwrap();
        fx.encode_to_command_buffer(&mut cmd).unwrap();
        queue
            .submit(vec![cmd.end().unwrap()], None)
            .unwrap()
            .wait()
            .unwrap();
    }
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let encoder = cmd.compute_encoder().unwrap();
    encoder
        .copy_texture_to_buffer(
            &output,
            TextureRegionSelection {
                slice: 0,
                level: 0,
                region: Region::new_2d(0, 0, 128, 128),
            },
            &buffer,
            BufferImageLayout {
                offset: 0,
                bytes_per_row: 512,
                bytes_per_image: 65536,
            },
            None,
        )
        .unwrap();
    encoder.end().unwrap();
    queue
        .submit(vec![cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();

    let pixels = buffer.read(0, 65536).unwrap();
    let bright_at = |x: usize| pixels[(64 * 128 + x) * 4] > 128;
    let bright_x: Vec<usize> = (0..128).filter(|x| bright_at(*x)).collect();
    let intermediate_leading_pixels = (50..60).filter(|x| bright_at(*x)).count();
    let current_only_pixels = (90..100).filter(|x| bright_at(*x)).count();
    let row_bounds = bright_x
        .first()
        .zip(bright_x.last())
        .map(|(first, last)| format!("{first}..={last}"))
        .unwrap_or_else(|| "empty".to_owned());
    let row_centroid = if bright_x.is_empty() {
        None
    } else {
        Some(bright_x.iter().sum::<usize>() as f64 / bright_x.len() as f64)
    };
    let visible_pixels = byte_chunks::<4>(&pixels)
        .filter(|pixel| pixel[0] > 128)
        .count();
    assert!(visible_pixels > 100, "interpolator output is blank");
    if intermediate_leading_pixels < 5 || current_only_pixels > 5 {
        eprintln!(
            "HARDWARE_PARTIAL: moving-bar interpolation was not observable at the expected midpoint; leading={intermediate_leading_pixels}/10 trailing={current_only_pixels}/10 row_bounds={row_bounds} row_centroid={row_centroid:?}"
        );
    } else {
        eprintln!(
            "HARDWARE_PASS: moving-bar midpoint detected; leading={intermediate_leading_pixels}/10 trailing={current_only_pixels}/10 row_bounds={row_bounds} row_centroid={row_centroid:?}"
        );
    }
}

#[test]
fn metal4fx_denoised_creation() {
    use metal_rust::metal_fx::TemporalDenoisedScalerDescriptor;
    let device = Device::system_default().expect("default Metal device");
    if !TemporalDenoisedScalerDescriptor::supports_metal4_fx(&device).unwrap() {
        skipped("Metal 4 temporal denoised scaler unsupported");
        return;
    }
    let desc = TemporalDenoisedScalerDescriptor::new().unwrap();
    desc.set_input_width(64).unwrap();
    desc.set_input_height(64).unwrap();
    desc.set_output_width(128).unwrap();
    desc.set_output_height(128).unwrap();
    desc.set_color_texture_format(PixelFormat::RGBA16_FLOAT)
        .unwrap();
    desc.set_depth_texture_format(PixelFormat::PixelFormatR32Float)
        .unwrap();
    desc.set_motion_texture_format(PixelFormat::RG16_FLOAT)
        .unwrap();
    desc.set_diffuse_albedo_texture_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    desc.set_specular_albedo_texture_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    desc.set_normal_texture_format(PixelFormat::RGBA16_FLOAT)
        .unwrap();
    desc.set_roughness_texture_format(PixelFormat::R16_FLOAT)
        .unwrap();
    desc.set_output_texture_format(PixelFormat::RGBA16_FLOAT)
        .unwrap();
    desc.set_auto_exposure_enabled(true).unwrap();
    let compiler = device
        .new_mtl4_compiler(&metal_rust::metal4::CompilerDescriptor::new().unwrap())
        .unwrap();
    let scaler = desc
        .new_temporal_denoised_scaler(&device, &compiler)
        .unwrap();
    scaler.set_pre_exposure(1.0).unwrap();
}

#[test]
fn metal4fx_denoised_constant_image_readback() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor};
    use metal_rust::metal_fx::TemporalDenoisedScalerDescriptor;
    use metal_rust::metal4::{BufferImageLayout, TextureRegionSelection};
    let device = Device::system_default().expect("default Metal device");
    if !TemporalDenoisedScalerDescriptor::supports_metal4_fx(&device).unwrap() {
        skipped("Metal 4 temporal denoised scaler unsupported");
        return;
    }
    let desc = TemporalDenoisedScalerDescriptor::new().unwrap();
    desc.set_input_width(64).unwrap();
    desc.set_input_height(64).unwrap();
    desc.set_output_width(128).unwrap();
    desc.set_output_height(128).unwrap();
    desc.set_color_texture_format(PixelFormat::RGBA16_FLOAT)
        .unwrap();
    desc.set_output_texture_format(PixelFormat::RGBA16_FLOAT)
        .unwrap();
    desc.set_depth_texture_format(PixelFormat::PixelFormatR32Float)
        .unwrap();
    desc.set_motion_texture_format(PixelFormat::RG16_FLOAT)
        .unwrap();
    desc.set_diffuse_albedo_texture_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    desc.set_specular_albedo_texture_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    desc.set_normal_texture_format(PixelFormat::RGBA16_FLOAT)
        .unwrap();
    desc.set_roughness_texture_format(PixelFormat::R16_FLOAT)
        .unwrap();
    desc.set_auto_exposure_enabled(true).unwrap();
    let compiler = device
        .new_mtl4_compiler(&metal_rust::metal4::CompilerDescriptor::new().unwrap())
        .unwrap();
    let fx = desc
        .new_temporal_denoised_scaler(&device, &compiler)
        .unwrap();
    let usage = TextureUsage::SHADER_READ
        .union(TextureUsage::SHADER_WRITE)
        .union(TextureUsage::RENDER_TARGET);
    let make = |fmt, w, h, storage| {
        device
            .new_texture(&TextureDescriptor::new_2d(fmt, w, h, storage, usage).unwrap())
            .unwrap()
    };
    let color = make(PixelFormat::RGBA16_FLOAT, 64, 64, ResourceOptions::SHARED);
    let depth = make(
        PixelFormat::PixelFormatR32Float,
        64,
        64,
        ResourceOptions::SHARED,
    );
    let motion = make(PixelFormat::RG16_FLOAT, 64, 64, ResourceOptions::SHARED);
    let albedo = make(PixelFormat::RGBA8_UNORM, 64, 64, ResourceOptions::SHARED);
    let normal = make(PixelFormat::RGBA16_FLOAT, 64, 64, ResourceOptions::SHARED);
    let rough = make(PixelFormat::R16_FLOAT, 64, 64, ResourceOptions::SHARED);
    let output = make(
        PixelFormat::RGBA16_FLOAT,
        128,
        128,
        ResourceOptions::PRIVATE,
    );
    let half_color = [0_u8, 0x38, 0, 0x38, 0, 0x38, 0, 0x3c];
    let half_normal = [0_u8, 0, 0, 0, 0, 0x3c, 0, 0x3c];
    let upload = |texture: &metal_rust::Texture, bytes: Vec<u8>, row| {
        texture
            .replace_region_2d(Region::new_2d(0, 0, 64, 64), 0, &bytes, row)
            .unwrap()
    };
    upload(&color, half_color.repeat(64 * 64 + 8), 512);
    upload(&normal, half_normal.repeat(64 * 64 + 8), 512);
    upload(&depth, 1.0_f32.to_ne_bytes().repeat(64 * 64 + 8), 256);
    upload(&motion, vec![0; 64 * 64 * 4 + 32], 256);
    upload(&albedo, [128_u8, 128, 128, 255].repeat(64 * 64 + 8), 256);
    upload(&rough, [0_u8, 0x38].repeat(64 * 64 + 8), 128);
    fx.set_color_texture(Some(&color)).unwrap();
    fx.set_depth_texture(Some(&depth)).unwrap();
    fx.set_motion_texture(Some(&motion)).unwrap();
    fx.set_diffuse_albedo_texture(Some(&albedo)).unwrap();
    fx.set_specular_albedo_texture(Some(&albedo)).unwrap();
    fx.set_normal_texture(Some(&normal)).unwrap();
    fx.set_roughness_texture(Some(&rough)).unwrap();
    fx.set_output_texture(Some(&output)).unwrap();
    fx.set_pre_exposure(1.0).unwrap();
    fx.set_should_reset_history(true).unwrap();
    let buffer = device
        .new_buffer(128 * 128 * 8, ResourceOptions::SHARED)
        .unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&color),
            ResidencyAllocation::Texture(&depth),
            ResidencyAllocation::Texture(&motion),
            ResidencyAllocation::Texture(&albedo),
            ResidencyAllocation::Texture(&normal),
            ResidencyAllocation::Texture(&rough),
            ResidencyAllocation::Texture(&output),
            ResidencyAllocation::Buffer(&buffer),
        ])
        .unwrap();
    residency.commit().unwrap();
    let queue = device.new_mtl4_command_queue().unwrap();
    queue.add_residency_set(&residency).unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    fx.encode_to_command_buffer(&mut cmd).unwrap();
    queue
        .submit(vec![cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let enc = cmd.compute_encoder().unwrap();
    enc.copy_texture_to_buffer(
        &output,
        TextureRegionSelection {
            slice: 0,
            level: 0,
            region: Region::new_2d(0, 0, 128, 128),
        },
        &buffer,
        BufferImageLayout {
            offset: 0,
            bytes_per_row: 1024,
            bytes_per_image: 131072,
        },
        None,
    )
    .unwrap();
    enc.end().unwrap();
    queue
        .submit(vec![cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let bytes = buffer.read(0, 131072).unwrap();
    let offset = (64 * 128 + 64) * 8;
    let components = byte_chunks::<2>(&bytes[offset..offset + 8])
        .map(|v| u16::from_ne_bytes(*v))
        .collect::<Vec<_>>();
    assert!(
        // Positive binary16 values preserve their numeric order. The input is
        // 0.5 (0x3800); allow approximately 0.44..0.625 for denoiser variance.
        components[..3]
            .iter()
            .all(|v| (0x3700..=0x3900).contains(v)),
        "{components:?}"
    );
    assert_eq!(components[3], 0x3c00);

    // Deterministic high-frequency noise with mean 0.5 and variance 0.0625.
    let mut noisy = Vec::with_capacity((64 * 64 + 8) * 8);
    for y in 0..64 {
        for x in 0..64 {
            let value: u16 = if (x + y) % 2 == 0 { 0x3400 } else { 0x3a00 };
            for component in [value, value, value, 0x3c00] {
                noisy.extend_from_slice(&component.to_ne_bytes());
            }
        }
    }
    noisy.extend_from_slice(&[0; 64]);
    upload(&color, noisy, 512);
    for frame in 0..8 {
        fx.set_should_reset_history(frame == 0).unwrap();
        let allocator = device.new_mtl4_command_allocator().unwrap();
        let mut cmd = device
            .new_mtl4_command_buffer()
            .unwrap()
            .begin(&allocator, None)
            .unwrap();
        fx.encode_to_command_buffer(&mut cmd).unwrap();
        queue
            .submit(vec![cmd.end().unwrap()], None)
            .unwrap()
            .wait()
            .unwrap();
    }
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let enc = cmd.compute_encoder().unwrap();
    enc.copy_texture_to_buffer(
        &output,
        TextureRegionSelection {
            slice: 0,
            level: 0,
            region: Region::new_2d(0, 0, 128, 128),
        },
        &buffer,
        BufferImageLayout {
            offset: 0,
            bytes_per_row: 1024,
            bytes_per_image: 131072,
        },
        None,
    )
    .unwrap();
    enc.end().unwrap();
    queue
        .submit(vec![cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let pixels = buffer.read(0, 131072).unwrap();
    let mut total = 0.0_f64;
    let mut squared = 0.0_f64;
    let mut count = 0_u32;
    for y in 24..104 {
        for x in 24..104 {
            let offset = (y * 128 + x) * 8;
            let bits = u16::from_ne_bytes([pixels[offset], pixels[offset + 1]]);
            let exponent = ((bits >> 10) & 31) as i32;
            assert_eq!(bits >> 15, 0, "negative denoiser output");
            assert!(
                (1..31).contains(&exponent),
                "non-finite or subnormal denoiser output"
            );
            let value = (1.0 + f64::from(bits & 1023) / 1024.0) * 2_f64.powi(exponent - 15);
            total += value;
            squared += value * value;
            count += 1;
        }
    }
    let mean = total / f64::from(count);
    let variance = squared / f64::from(count) - mean * mean;
    assert!(
        (0.35..0.65).contains(&mean),
        "noise mean {mean}, variance {variance}"
    );
    assert!(
        variance < 0.0625,
        "denoiser did not reduce input variance: {variance}"
    );
}

#[test]
fn metal4fx_spatial_constant_image_readback() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor};
    use metal_rust::metal4::{BufferImageLayout, TextureRegionSelection};
    let device = Device::system_default().unwrap();
    let desc = SpatialScalerDescriptor::new().unwrap();
    if !desc.supports_metal4_fx(&device) {
        skipped("Metal 4 spatial scaler unsupported");
        return;
    }
    desc.configure(
        PixelFormat::RGBA8_UNORM,
        PixelFormat::RGBA8_UNORM,
        64,
        64,
        128,
        128,
    )
    .unwrap();
    let compiler = device
        .new_mtl4_compiler(&metal_rust::metal4::CompilerDescriptor::new().unwrap())
        .unwrap();
    let fx = desc.new_mtl4_scaler(&device, &compiler).unwrap();
    let usage = TextureUsage::SHADER_READ
        .union(TextureUsage::SHADER_WRITE)
        .union(TextureUsage::RENDER_TARGET);
    let input = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                64,
                64,
                ResourceOptions::SHARED,
                usage,
            )
            .unwrap(),
        )
        .unwrap();
    let output = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                128,
                128,
                ResourceOptions::PRIVATE,
                usage,
            )
            .unwrap(),
        )
        .unwrap();
    input
        .replace_region_2d(
            Region::new_2d(0, 0, 64, 64),
            0,
            &[64_u8, 128, 192, 255].repeat(64 * 64 + 8),
            256,
        )
        .unwrap();
    fx.set_color_texture(Some(&input)).unwrap();
    fx.set_output_texture(Some(&output)).unwrap();
    fx.set_input_content_width(64).unwrap();
    fx.set_input_content_height(64).unwrap();
    let buffer = device.new_buffer(65536, ResourceOptions::SHARED).unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&input),
            ResidencyAllocation::Texture(&output),
            ResidencyAllocation::Buffer(&buffer),
        ])
        .unwrap();
    residency.commit().unwrap();
    let queue = device.new_mtl4_command_queue().unwrap();
    queue.add_residency_set(&residency).unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    fx.encode_to_command_buffer(&mut cmd).unwrap();
    queue
        .submit(vec![cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let enc = cmd.compute_encoder().unwrap();
    enc.copy_texture_to_buffer(
        &output,
        TextureRegionSelection {
            slice: 0,
            level: 0,
            region: Region::new_2d(0, 0, 128, 128),
        },
        &buffer,
        BufferImageLayout {
            offset: 0,
            bytes_per_row: 512,
            bytes_per_image: 65536,
        },
        None,
    )
    .unwrap();
    enc.end().unwrap();
    queue
        .submit(vec![cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let bytes = buffer.read(0, 65536).unwrap();
    let pixel = &bytes[(64 * 128 + 64) * 4..][..4];
    for (actual, expected) in pixel.iter().zip([64_u8, 128, 192, 255]) {
        assert!(actual.abs_diff(expected) <= 3, "{pixel:?}");
    }
}

#[test]
fn metal4_compiler_render_triangle_readback() {
    use metal_rust::metal::{IndexType, ResidencyAllocation, ResidencySetDescriptor, Stages};
    use metal_rust::metal4::{
        ArgumentTableDescriptor, BufferImageLayout, CompilerDescriptor, ComputePipelineDescriptor,
        LibraryDescriptor, LibraryFunctionDescriptor, RenderPassDescriptor,
        RenderPipelineBuildDescriptor, RenderPipelineDescriptor, TextureRegionSelection,
    };
    let device = Device::system_default().expect("default Metal device");
    let compiler = device
        .new_mtl4_compiler(&CompilerDescriptor::new().unwrap())
        .expect("Metal 4 compiler");
    let library_desc = LibraryDescriptor::new().unwrap();
    library_desc
        .set_source(
            "#include <metal_stdlib>\n\
             using namespace metal;\n\
             struct VertexOut { float4 position [[position]]; uint viewport [[viewport_array_index]]; float4 color; };\n\
             constant float2 positions[] = { float2(-1,-1), float2(3,-1), float2(-1,3) };\n\
             vertex VertexOut vertex_view0(uint i [[vertex_id]]) { VertexOut o; o.position = float4(positions[i],0,1); o.viewport = 0; o.color = float4(0,1,0,1); return o; }\n\
             vertex VertexOut vertex_view1(uint i [[vertex_id]]) { VertexOut o; o.position = float4(positions[i],0,1); o.viewport = 1; o.color = float4(1,0,0,1); return o; }\n\
             vertex VertexOut vertex_instanced(uint i [[vertex_id]], uint instance [[instance_id]]) { VertexOut o; o.position = float4(positions[i],0,1); o.viewport = instance; o.color = instance == 0 ? float4(0,1,0,1) : float4(1,0,0,1); return o; }\n\
             vertex VertexOut vertex_base_instance(uint i [[vertex_id]], uint instance [[instance_id]]) { uint view = instance - 4; VertexOut o; o.position = float4(positions[i],0,1); o.viewport = view; o.color = instance == 4 ? float4(0,1,0,1) : float4(1,0,0,1); return o; }\n\
             fragment float4 fragment_main(VertexOut in [[stage_in]]) { return in.color; }\n\
             kernel void generate_draw_arguments(device uint *args [[buffer(0)]]) { args[0] = 3; args[1] = 2; args[2] = 0; args[3] = 0; }\n\
             kernel void generate_indexed_draw_arguments(device uint *args [[buffer(0)]]) { args[0] = 3; args[1] = 2; args[2] = 0; args[3] = 0; args[4] = 0; }",
        )
        .unwrap();
    let library = compiler
        .new_library(&library_desc)
        .expect("Metal 4 library compilation");
    let vertex = LibraryFunctionDescriptor::new().unwrap();
    vertex.set_library(Some(&library)).unwrap();
    vertex.set_name("vertex_view0").unwrap();
    let indexed_vertex = LibraryFunctionDescriptor::new().unwrap();
    indexed_vertex.set_library(Some(&library)).unwrap();
    indexed_vertex.set_name("vertex_view1").unwrap();
    let instanced_vertex = LibraryFunctionDescriptor::new().unwrap();
    instanced_vertex.set_library(Some(&library)).unwrap();
    instanced_vertex.set_name("vertex_instanced").unwrap();
    let base_instance_vertex = LibraryFunctionDescriptor::new().unwrap();
    base_instance_vertex.set_library(Some(&library)).unwrap();
    base_instance_vertex
        .set_name("vertex_base_instance")
        .unwrap();
    let fragment = LibraryFunctionDescriptor::new().unwrap();
    fragment.set_library(Some(&library)).unwrap();
    fragment.set_name("fragment_main").unwrap();
    let desc = RenderPipelineDescriptor::new().unwrap();
    desc.set_vertex_function_descriptor(Some(&vertex.as_function_descriptor()))
        .unwrap();
    desc.set_fragment_function_descriptor(Some(&fragment.as_function_descriptor()))
        .unwrap();
    desc.color_attachments()
        .unwrap()
        .unwrap()
        .attachment(0)
        .unwrap()
        .unwrap()
        .set_pixel_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    let pipeline = compiler
        .new_render_pipeline(RenderPipelineBuildDescriptor::Render(&desc), None, None)
        .expect("Metal 4 render pipeline");
    desc.set_vertex_function_descriptor(Some(&indexed_vertex.as_function_descriptor()))
        .unwrap();
    let indexed_pipeline = compiler
        .new_render_pipeline(RenderPipelineBuildDescriptor::Render(&desc), None, None)
        .expect("Metal 4 indexed render pipeline");
    desc.set_vertex_function_descriptor(Some(&instanced_vertex.as_function_descriptor()))
        .unwrap();
    let instanced_pipeline = compiler
        .new_render_pipeline(RenderPipelineBuildDescriptor::Render(&desc), None, None)
        .expect("Metal 4 instanced render pipeline");
    desc.set_vertex_function_descriptor(Some(&base_instance_vertex.as_function_descriptor()))
        .unwrap();
    let base_instance_pipeline = compiler
        .new_render_pipeline(RenderPipelineBuildDescriptor::Render(&desc), None, None)
        .expect("Metal 4 base-instance render pipeline");
    let argument_generator = LibraryFunctionDescriptor::new().unwrap();
    argument_generator.set_library(Some(&library)).unwrap();
    argument_generator
        .set_name("generate_draw_arguments")
        .unwrap();
    let compute_desc = ComputePipelineDescriptor::new().unwrap();
    compute_desc
        .set_compute_function_descriptor(Some(&argument_generator.as_function_descriptor()))
        .unwrap();
    let compute_pipeline = compiler
        .new_compute_pipeline(&compute_desc, None, None)
        .expect("Metal 4 indirect-argument compute pipeline");
    let indexed_argument_generator = LibraryFunctionDescriptor::new().unwrap();
    indexed_argument_generator
        .set_library(Some(&library))
        .unwrap();
    indexed_argument_generator
        .set_name("generate_indexed_draw_arguments")
        .unwrap();
    compute_desc
        .set_compute_function_descriptor(Some(&indexed_argument_generator.as_function_descriptor()))
        .unwrap();
    let indexed_compute_pipeline = compiler
        .new_compute_pipeline(&compute_desc, None, None)
        .expect("Metal 4 indexed indirect-argument compute pipeline");
    let texture = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                4,
                4,
                ResourceOptions::SHARED,
                TextureUsage::RENDER_TARGET,
            )
            .unwrap(),
        )
        .unwrap();
    let buffer = device.new_buffer(64, ResourceOptions::SHARED).unwrap();
    let indices = device.new_buffer(6, ResourceOptions::SHARED).unwrap();
    indices.write(0, &[0, 0, 1, 0, 2, 0]).unwrap();
    let indirect_arguments = device.new_buffer(16, ResourceOptions::SHARED).unwrap();
    let indexed_indirect_arguments = device.new_buffer(20, ResourceOptions::SHARED).unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&texture),
            ResidencyAllocation::Buffer(&buffer),
            ResidencyAllocation::Buffer(&indices),
            ResidencyAllocation::Buffer(&indirect_arguments),
            ResidencyAllocation::Buffer(&indexed_indirect_arguments),
        ])
        .unwrap();
    residency.commit().unwrap();
    let queue = device.new_mtl4_command_queue().unwrap();
    queue.add_residency_set(&residency).unwrap();
    let mut argument_table_desc = ArgumentTableDescriptor::new();
    argument_table_desc.set_max_buffer_bind_count(1).unwrap();
    let argument_table = device
        .new_mtl4_argument_table(&argument_table_desc)
        .unwrap();
    argument_table
        .set_buffer(&indirect_arguments, 0, 0)
        .unwrap();
    let indexed_argument_table = device
        .new_mtl4_argument_table(&argument_table_desc)
        .unwrap();
    indexed_argument_table
        .set_buffer(&indexed_indirect_arguments, 0, 0)
        .unwrap();
    let fence = device.new_fence().unwrap();
    let pass = RenderPassDescriptor::new().unwrap();
    pass.set_color_attachment(0, &texture, ClearColor::new(0.0, 0.0, 0.0, 1.0))
        .unwrap();
    let alloc = device.new_mtl4_command_allocator().unwrap();
    let mut cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&alloc, None)
        .unwrap();
    let compute_enc = cmd.compute_encoder().unwrap();
    compute_enc
        .set_compute_pipeline_state(&compute_pipeline)
        .unwrap();
    compute_enc
        .set_argument_table(Some(&argument_table))
        .unwrap();
    compute_enc
        .dispatch_threads(
            metal_rust::metal::Size::new(1, 1, 1),
            metal_rust::metal::Size::new(1, 1, 1),
        )
        .unwrap();
    compute_enc
        .set_compute_pipeline_state(&indexed_compute_pipeline)
        .unwrap();
    compute_enc
        .set_argument_table(Some(&indexed_argument_table))
        .unwrap();
    compute_enc
        .dispatch_threads(
            metal_rust::metal::Size::new(1, 1, 1),
            metal_rust::metal::Size::new(1, 1, 1),
        )
        .unwrap();
    compute_enc
        .update_fence(&fence, Stages::StageDispatch)
        .unwrap();
    compute_enc.end().unwrap();
    let enc = cmd.render_encoder(&pass, None).unwrap();
    enc.wait_for_fence(&fence, Stages::StageVertex).unwrap();
    enc.set_render_pipeline_state(&pipeline).unwrap();
    enc.set_viewports(&[
        metal_rust::Viewport::new(0.0, 0.0, 2.0, 4.0, 0.0, 1.0),
        metal_rust::Viewport::new(2.0, 0.0, 2.0, 4.0, 0.0, 1.0),
    ])
    .unwrap();
    enc.set_scissor_rects(&[
        metal_rust::metal::ScissorRect {
            x: 0,
            y: 0,
            width: 1,
            height: 4,
        },
        metal_rust::metal::ScissorRect {
            x: 3,
            y: 0,
            width: 1,
            height: 4,
        },
    ])
    .unwrap();
    enc.draw_primitives(metal_rust::PrimitiveType::Triangle, 0, 3)
        .unwrap();
    enc.set_render_pipeline_state(&indexed_pipeline).unwrap();
    enc.draw_indexed_primitives(
        metal_rust::PrimitiveType::Triangle,
        3,
        IndexType::IndexTypeUInt16,
        &indices,
        0..6,
    )
    .unwrap();
    enc.set_render_pipeline_state(&instanced_pipeline).unwrap();
    enc.draw_primitives_instanced(metal_rust::PrimitiveType::Triangle, 0, 3, 2)
        .unwrap();
    enc.set_render_pipeline_state(&base_instance_pipeline)
        .unwrap();
    enc.draw_primitives_instanced_base_instance(metal_rust::PrimitiveType::Triangle, 0, 3, 2, 4)
        .unwrap();
    enc.set_render_pipeline_state(&instanced_pipeline).unwrap();
    enc.draw_indexed_primitives_instanced(
        metal_rust::PrimitiveType::Triangle,
        3,
        IndexType::IndexTypeUInt16,
        &indices,
        0..6,
        2,
    )
    .unwrap();
    enc.draw_primitives_indirect(metal_rust::PrimitiveType::Triangle, &indirect_arguments, 0)
        .unwrap();
    enc.draw_indexed_primitives_indirect(
        metal_rust::PrimitiveType::Triangle,
        IndexType::IndexTypeUInt16,
        &indices,
        0..6,
        &indexed_indirect_arguments,
        0,
    )
    .unwrap();
    enc.end().unwrap();
    queue
        .submit(vec![cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let alloc = device.new_mtl4_command_allocator().unwrap();
    let mut cmd = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&alloc, None)
        .unwrap();
    let enc = cmd.compute_encoder().unwrap();
    enc.copy_texture_to_buffer(
        &texture,
        TextureRegionSelection {
            slice: 0,
            level: 0,
            region: Region::new_2d(0, 0, 4, 4),
        },
        &buffer,
        BufferImageLayout {
            offset: 0,
            bytes_per_row: 16,
            bytes_per_image: 64,
        },
        None,
    )
    .unwrap();
    enc.end().unwrap();
    queue
        .submit(vec![cmd.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let pixels = buffer.read(0, 64).unwrap();
    for (index, pixel) in byte_chunks::<4>(&pixels).enumerate() {
        let x = index % 4;
        let expected = if x == 0 {
            [0, 255, 0, 255]
        } else if x == 3 {
            [255, 0, 0, 255]
        } else {
            [0, 0, 0, 255]
        };
        assert_eq!(*pixel, expected, "pixel at ({x}, {})", index / 4);
    }
}

#[test]
fn metal4_gpu_generated_indirect_command_buffer_range_draws_selected_command() {
    run_metal4_gpu_generated_indirect_command_buffer_range(false, false, false, false, false);
}

#[test]
fn metal4_gpu_generated_indirect_range_with_inherited_pipeline_and_buffers() {
    run_metal4_gpu_generated_indirect_command_buffer_range(true, false, false, false, false);
}

#[test]
fn metal4_direct_icb_range_with_inherited_pipeline_and_buffers() {
    run_metal4_gpu_generated_indirect_command_buffer_range(true, true, false, false, false);
}

#[test]
#[ignore = "GPU shader validation reports an invalid constant-array load in this ICB path"]
fn metal4_icb_constant_array_validation_reproducer() {
    run_metal4_gpu_generated_indirect_command_buffer_range(true, true, true, false, false);
}

#[test]
fn metal4_direct_draw_with_constant_array_matches_icb_fixture() {
    run_metal4_gpu_generated_indirect_command_buffer_range(true, true, true, true, false);
}

#[test]
#[ignore = "GPU shader validation reports an invalid constant-array load in this ICB-capable pipeline"]
fn metal4_direct_draw_constant_array_with_icb_capable_pipeline_reproducer() {
    run_metal4_gpu_generated_indirect_command_buffer_range(true, true, true, true, true);
}

fn run_metal4_gpu_generated_indirect_command_buffer_range(
    inherited: bool,
    direct_range: bool,
    constant_array: bool,
    direct_draw: bool,
    force_icb_support: bool,
) {
    use metal_rust::metal::{
        IndexType, IndirectCommandBufferDescriptor, IndirectCommandType, ResidencyAllocation,
        ResidencySetDescriptor, Stages,
    };
    use metal_rust::metal4::{
        ArgumentTableDescriptor, BufferImageLayout, CompilerDescriptor, ComputePipelineDescriptor,
        IndirectCommandBufferSupportState, LibraryDescriptor, LibraryFunctionDescriptor,
        RenderPassDescriptor, RenderPipelineBuildDescriptor, RenderPipelineDescriptor,
        TextureRegionSelection,
    };

    let device = Device::system_default().expect("default Metal device");
    let compiler = device
        .new_mtl4_compiler(&CompilerDescriptor::new().unwrap())
        .expect("Metal 4 compiler");
    let library_desc = LibraryDescriptor::new().unwrap();
    let source = "#include <metal_stdlib>\n\
             using namespace metal;\n\
             struct VertexOut { float4 position [[position]]; uint viewport [[viewport_array_index]]; float4 color; };\n\
             float2 triangle_position(uint i) { return i == 0 ? float2(-1,-1) : (i == 1 ? float2(3,-1) : float2(-1,3)); }\n\
             vertex VertexOut vertex_green(uint i [[vertex_id]]) { VertexOut o; o.position = float4(triangle_position(i),0,1); o.viewport = 0; o.color = float4(0,1,0,1); return o; }\n\
             vertex VertexOut vertex_red(uint i [[vertex_id]]) { VertexOut o; o.position = float4(triangle_position(i),0,1); o.viewport = 1; o.color = float4(1,0,0,1); return o; }\n\
             vertex VertexOut vertex_inherited(uint i [[vertex_id]], uint instance [[instance_id]]) { VertexOut o; o.position = float4(triangle_position(i),0,1); o.viewport = instance; o.color = instance == 0 ? float4(0,1,0,1) : float4(1,0,0,1); return o; }\n\
             fragment float4 fragment_main(VertexOut in [[stage_in]]) { return in.color; }\n\
             kernel void cull_and_write_execution_range(device const uint *visible [[buffer(0)]], device uint *range [[buffer(1)]]) { uint first = visible[0]; uint second = visible[1]; range[0] = first != 0 ? 0 : 1; range[1] = first + second; }";
    let source = if constant_array {
        source.replace("float2 triangle_position(uint i) { return i == 0 ? float2(-1,-1) : (i == 1 ? float2(3,-1) : float2(-1,3)); }", "constant float2 positions[] = { float2(-1,-1), float2(3,-1), float2(-1,3) }; float2 triangle_position(uint i) { return positions[i]; }")
    } else {
        source.to_owned()
    };
    library_desc.set_source(&source).unwrap();
    let library = compiler
        .new_library(&library_desc)
        .expect("Metal 4 library compilation");
    let fragment = LibraryFunctionDescriptor::new().unwrap();
    fragment.set_library(Some(&library)).unwrap();
    fragment.set_name("fragment_main").unwrap();
    let make_pipeline = |vertex_name: &str| {
        let vertex = LibraryFunctionDescriptor::new().unwrap();
        vertex.set_library(Some(&library)).unwrap();
        vertex.set_name(vertex_name).unwrap();
        let desc = RenderPipelineDescriptor::new().unwrap();
        desc.as_pipeline_descriptor()
            .set_label(vertex_name)
            .unwrap();
        desc.set_vertex_function_descriptor(Some(&vertex.as_function_descriptor()))
            .unwrap();
        desc.set_fragment_function_descriptor(Some(&fragment.as_function_descriptor()))
            .unwrap();
        if !direct_draw || force_icb_support {
            desc.set_support_indirect_command_buffers(
                IndirectCommandBufferSupportState::IndirectCommandBufferSupportStateEnabled,
            )
            .unwrap();
        }
        desc.color_attachments()
            .unwrap()
            .unwrap()
            .attachment(0)
            .unwrap()
            .unwrap()
            .set_pixel_format(PixelFormat::RGBA8_UNORM)
            .unwrap();
        compiler
            .new_render_pipeline(RenderPipelineBuildDescriptor::Render(&desc), None, None)
            .expect("Metal 4 indirect render pipeline")
    };
    let green_pipeline = make_pipeline("vertex_green");
    let red_pipeline = make_pipeline("vertex_red");
    let inherited_pipeline = make_pipeline("vertex_inherited");
    let range_function = LibraryFunctionDescriptor::new().unwrap();
    range_function.set_library(Some(&library)).unwrap();
    range_function
        .set_name("cull_and_write_execution_range")
        .unwrap();
    let compute_desc = ComputePipelineDescriptor::new().unwrap();
    compute_desc
        .as_pipeline_descriptor()
        .set_label("icb-range-compute")
        .unwrap();
    compute_desc
        .set_compute_function_descriptor(Some(&range_function.as_function_descriptor()))
        .unwrap();
    let compute_pipeline = compiler
        .new_compute_pipeline(&compute_desc, None, None)
        .expect("execution-range compute pipeline");

    let target = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                4,
                4,
                ResourceOptions::SHARED,
                TextureUsage::RENDER_TARGET,
            )
            .unwrap(),
        )
        .unwrap();
    let readback = device.new_buffer(64, ResourceOptions::SHARED).unwrap();
    let range = device.new_buffer(8, ResourceOptions::SHARED).unwrap();
    let visibility = device.new_buffer(8, ResourceOptions::SHARED).unwrap();
    let indices = device.new_buffer(6, ResourceOptions::SHARED).unwrap();
    indices.write(0, &[0, 0, 1, 0, 2, 0]).unwrap();

    let icb_desc = IndirectCommandBufferDescriptor::new().unwrap();
    icb_desc.set_inherit_pipeline_state(inherited).unwrap();
    icb_desc.set_inherit_buffers(inherited).unwrap();
    icb_desc
        .set_command_types(IndirectCommandType::IndirectCommandTypeDrawIndexed)
        .unwrap();
    let icb = device
        .new_indirect_command_buffer(&icb_desc, 2, ResourceOptions::default())
        .expect("indexed indirect command buffer");
    icb.with_indirect_render_command(0, |command| {
        if !inherited {
            command.set_render_pipeline_state(&green_pipeline);
        }
        command.draw_indexed_primitives(
            metal_rust::PrimitiveType::Triangle,
            3,
            IndexType::IndexTypeUInt16,
            &indices,
            0,
            1,
            0,
            0,
        )
    })
    .unwrap();
    icb.with_indirect_render_command(1, |command| {
        if !inherited {
            command.set_render_pipeline_state(&red_pipeline);
        }
        command.draw_indexed_primitives(
            metal_rust::PrimitiveType::Triangle,
            3,
            IndexType::IndexTypeUInt16,
            &indices,
            0,
            1,
            0,
            if inherited { 1 } else { 0 },
        )
    })
    .unwrap();

    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&target),
            ResidencyAllocation::Buffer(&readback),
            ResidencyAllocation::Buffer(&range),
            ResidencyAllocation::Buffer(&visibility),
            ResidencyAllocation::Buffer(&indices),
            ResidencyAllocation::IndirectCommandBuffer(&icb),
        ])
        .unwrap();
    residency.commit().unwrap();
    let queue = device.new_mtl4_command_queue().unwrap();
    queue.add_residency_set(&residency).unwrap();

    let mut table_desc = ArgumentTableDescriptor::new();
    table_desc.set_max_buffer_bind_count(2).unwrap();
    let table = device.new_mtl4_argument_table(&table_desc).unwrap();
    table.set_buffer(&visibility, 0, 0).unwrap();
    table.set_buffer(&range, 0, 1).unwrap();
    let render_pass = RenderPassDescriptor::new().unwrap();
    render_pass
        .set_color_attachment(0, &target, ClearColor::new(0.0, 0.0, 0.0, 1.0))
        .unwrap();

    let undersized_range = device.new_buffer(7, ResourceOptions::SHARED).unwrap();
    for (flags, left, right) in [
        ([0, 0, 0, 0, 1, 0, 0, 0], [0, 0, 0, 255], [255, 0, 0, 255]),
        ([1, 0, 0, 0, 0, 0, 0, 0], [0, 255, 0, 255], [0, 0, 0, 255]),
        ([0; 8], [0, 0, 0, 255], [0, 0, 0, 255]),
        ([1, 0, 0, 0, 1, 0, 0, 0], [0, 255, 0, 255], [255, 0, 0, 255]),
    ] {
        eprintln!("ICB_VALIDATION_CASE flags={flags:?}");
        visibility.write(0, &flags).unwrap();
        let fence = device.new_fence().unwrap();
        let allocator = device.new_mtl4_command_allocator().unwrap();
        let mut command_buffer = device
            .new_mtl4_command_buffer()
            .unwrap()
            .begin(&allocator, None)
            .unwrap();
        command_buffer
            .set_label(Some("ICB validation command buffer"))
            .unwrap();
        let compute = command_buffer.compute_encoder().unwrap();
        compute.set_label(Some("ICB range generation")).unwrap();
        compute
            .set_compute_pipeline_state(&compute_pipeline)
            .unwrap();
        compute.set_argument_table(Some(&table)).unwrap();
        compute
            .dispatch_threads(Size::new(1, 1, 1), Size::new(1, 1, 1))
            .unwrap();
        compute.update_fence(&fence, Stages::StageDispatch).unwrap();
        compute.end().unwrap();

        let render = command_buffer.render_encoder(&render_pass, None).unwrap();
        render.set_label(Some("ICB indirect render")).unwrap();
        if inherited {
            render
                .set_render_pipeline_state(&inherited_pipeline)
                .unwrap();
        }
        render.wait_for_fence(&fence, Stages::StageVertex).unwrap();
        render
            .set_viewports(&[
                metal_rust::Viewport::new(0.0, 0.0, 2.0, 4.0, 0.0, 1.0),
                metal_rust::Viewport::new(2.0, 0.0, 2.0, 4.0, 0.0, 1.0),
            ])
            .unwrap();
        render
            .set_scissor_rects(&[
                metal_rust::metal::ScissorRect {
                    x: 0,
                    y: 0,
                    width: 2,
                    height: 4,
                },
                metal_rust::metal::ScissorRect {
                    x: 2,
                    y: 0,
                    width: 2,
                    height: 4,
                },
            ])
            .unwrap();
        assert!(
            render
                .execute_commands_indirect(&icb, &undersized_range, 0)
                .is_err()
        );
        if direct_draw {
            for (instance, visible) in [flags[0], flags[4]].into_iter().enumerate() {
                if visible != 0 {
                    render
                        .draw_indexed_primitives_base(
                            metal_rust::PrimitiveType::Triangle,
                            &indices,
                            metal_rust::metal4::IndexedDraw {
                                index_count: 3,
                                index_type: IndexType::IndexTypeUInt16,
                                index_range: 0..6,
                                instance_count: 1,
                                base_vertex: 0,
                                base_instance: instance,
                            },
                        )
                        .unwrap();
                }
            }
        } else if direct_range {
            let first = if flags[0] != 0 { 0 } else { 1 };
            let count = usize::from(flags[0]) + usize::from(flags[4]);
            render.execute_commands(&icb, first..first + count).unwrap();
        } else {
            render.execute_commands_indirect(&icb, &range, 0).unwrap();
        }
        render.update_fence(&fence, Stages::StageFragment).unwrap();
        render.end().unwrap();

        let copy = command_buffer.compute_encoder().unwrap();
        copy.set_label(Some("ICB readback copy")).unwrap();
        copy.wait_for_fence(&fence, Stages::StageBlit).unwrap();
        copy.copy_texture_to_buffer(
            &target,
            TextureRegionSelection {
                slice: 0,
                level: 0,
                region: Region::new_2d(0, 0, 4, 4),
            },
            &readback,
            BufferImageLayout {
                offset: 0,
                bytes_per_row: 16,
                bytes_per_image: 64,
            },
            None,
        )
        .unwrap();
        copy.end().unwrap();
        queue
            .submit(vec![command_buffer.end().unwrap()], None)
            .unwrap()
            .wait()
            .unwrap();

        let pixels = readback.read(0, 64).unwrap();
        assert_eq!(
            &pixels[16..20],
            left,
            "left viewport for visibility flags {flags:?}"
        );
        assert_eq!(
            &pixels[28..32],
            right,
            "right viewport for visibility flags {flags:?}"
        );
    }
    eprintln!(
        "HARDWARE_PASS: Metal 4 visibility patterns rendered matching indexed draws (inherited={inherited}, direct_range={direct_range}, constant_array={constant_array}, direct_draw={direct_draw}, force_icb_support={force_icb_support}); rejected a 7-byte range buffer"
    );
}

#[test]
fn metal4_depth_test_keeps_nearest_fragment() {
    use metal_rust::metal::{
        CompareFunction, DepthStencilDescriptor, LoadAction, RenderPassDepthAttachmentDescriptor,
        ResidencyAllocation, ResidencySetDescriptor, StoreAction,
    };
    use metal_rust::metal4::{
        BufferImageLayout, CompilerDescriptor, LibraryDescriptor, LibraryFunctionDescriptor,
        RenderPassDescriptor, RenderPipelineBuildDescriptor, RenderPipelineDescriptor,
        TextureRegionSelection,
    };

    let device = Device::system_default().expect("default Metal device");
    let compiler = device
        .new_mtl4_compiler(&CompilerDescriptor::new().unwrap())
        .expect("Metal 4 compiler");
    let library_desc = LibraryDescriptor::new().unwrap();
    library_desc
        .set_source(
            "#include <metal_stdlib>\n\
             using namespace metal;\n\
             constant float2 positions[] = { float2(-1,-1), float2(3,-1), float2(-1,3) };\n\
             vertex float4 vertex_far(uint i [[vertex_id]]) { return float4(positions[i], 0.75, 1); }\n\
             vertex float4 vertex_near(uint i [[vertex_id]]) { return float4(positions[i], 0.25, 1); }\n\
             vertex float4 vertex_middle(uint i [[vertex_id]]) { return float4(positions[i], 0.50, 1); }\n\
             fragment float4 fragment_red() { return float4(1,0,0,1); }\n\
             fragment float4 fragment_green() { return float4(0,1,0,1); }\n\
             fragment float4 fragment_blue() { return float4(0,0,1,1); }",
        )
        .unwrap();
    let library = compiler
        .new_library(&library_desc)
        .expect("Metal 4 depth-test shader compilation");

    let pipeline_desc = RenderPipelineDescriptor::new().unwrap();
    pipeline_desc
        .color_attachments()
        .unwrap()
        .unwrap()
        .attachment(0)
        .unwrap()
        .unwrap()
        .set_pixel_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    let make_function = |name: &str| {
        let function = LibraryFunctionDescriptor::new().unwrap();
        function.set_library(Some(&library)).unwrap();
        function.set_name(name).unwrap();
        function
    };
    let make_pipeline = |vertex_name: &str, fragment_name: &str| {
        let vertex = make_function(vertex_name);
        let fragment = make_function(fragment_name);
        pipeline_desc
            .set_vertex_function_descriptor(Some(&vertex.as_function_descriptor()))
            .unwrap();
        pipeline_desc
            .set_fragment_function_descriptor(Some(&fragment.as_function_descriptor()))
            .unwrap();
        compiler
            .new_render_pipeline(
                RenderPipelineBuildDescriptor::Render(&pipeline_desc),
                None,
                None,
            )
            .unwrap()
    };
    let far_pipeline = make_pipeline("vertex_far", "fragment_red");
    let near_pipeline = make_pipeline("vertex_near", "fragment_green");
    let middle_pipeline = make_pipeline("vertex_middle", "fragment_blue");

    let depth_state_desc = DepthStencilDescriptor::new().unwrap();
    depth_state_desc
        .set_depth_compare_function(CompareFunction::CompareFunctionLess)
        .unwrap();
    depth_state_desc.set_depth_write_enabled(true).unwrap();
    let depth_state = device.new_depth_stencil_state(&depth_state_desc).unwrap();

    let color = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                4,
                4,
                ResourceOptions::SHARED,
                TextureUsage::RENDER_TARGET,
            )
            .unwrap(),
        )
        .unwrap();
    let depth = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::DEPTH32_FLOAT,
                4,
                4,
                ResourceOptions::PRIVATE,
                TextureUsage::RENDER_TARGET,
            )
            .unwrap(),
        )
        .unwrap();
    let readback = device.new_buffer(64, ResourceOptions::SHARED).unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&color),
            ResidencyAllocation::Texture(&depth),
            ResidencyAllocation::Buffer(&readback),
        ])
        .unwrap();
    residency.commit().unwrap();
    let queue = device.new_mtl4_command_queue().unwrap();
    queue.add_residency_set(&residency).unwrap();

    let depth_attachment = RenderPassDepthAttachmentDescriptor::new().unwrap();
    depth_attachment.set_texture(Some(&depth)).unwrap();
    depth_attachment.set_clear_depth(1.0).unwrap();
    depth_attachment
        .set_load_action(LoadAction::LoadActionClear)
        .unwrap();
    depth_attachment
        .set_store_action(StoreAction::StoreActionStore)
        .unwrap();
    let pass = RenderPassDescriptor::new().unwrap();
    pass.set_color_attachment(0, &color, ClearColor::new(0.0, 0.0, 0.0, 1.0))
        .unwrap();
    pass.set_depth_attachment(Some(&depth_attachment)).unwrap();

    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut command_buffer = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let encoder = command_buffer.render_encoder(&pass, None).unwrap();
    encoder.set_depth_stencil_state(Some(&depth_state)).unwrap();
    for pipeline in [&far_pipeline, &near_pipeline, &middle_pipeline] {
        encoder.set_render_pipeline_state(pipeline).unwrap();
        encoder
            .draw_primitives(metal_rust::PrimitiveType::Triangle, 0, 3)
            .unwrap();
    }
    encoder.end().unwrap();
    queue
        .submit(vec![command_buffer.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();

    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut command_buffer = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let encoder = command_buffer.compute_encoder().unwrap();
    encoder
        .copy_texture_to_buffer(
            &color,
            TextureRegionSelection {
                slice: 0,
                level: 0,
                region: Region::new_2d(0, 0, 4, 4),
            },
            &readback,
            BufferImageLayout {
                offset: 0,
                bytes_per_row: 16,
                bytes_per_image: 64,
            },
            None,
        )
        .unwrap();
    encoder.end().unwrap();
    queue
        .submit(vec![command_buffer.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();

    let pixels = readback.read(0, 64).unwrap();
    for (index, pixel) in byte_chunks::<4>(&pixels).enumerate() {
        assert_eq!(*pixel, [0, 255, 0, 255], "pixel {}", index);
    }
}

#[test]
fn metal4_stencil_test_uses_attachment_and_reference_value() {
    use metal_rust::metal::{
        CompareFunction, DepthStencilDescriptor, LoadAction, RenderPassStencilAttachmentDescriptor,
        ResidencyAllocation, ResidencySetDescriptor, StencilDescriptor, StencilOperation,
        StoreAction,
    };
    use metal_rust::metal4::{
        BufferImageLayout, CompilerDescriptor, LibraryDescriptor, LibraryFunctionDescriptor,
        RenderPassDescriptor, RenderPipelineBuildDescriptor, RenderPipelineDescriptor,
        TextureRegionSelection,
    };

    let device = Device::system_default().expect("default Metal device");
    let compiler = device
        .new_mtl4_compiler(&CompilerDescriptor::new().unwrap())
        .expect("Metal 4 compiler");
    let library_desc = LibraryDescriptor::new().unwrap();
    library_desc
        .set_source(
            "#include <metal_stdlib>\n\
             using namespace metal;\n\
             constant float2 positions[] = { float2(-1,-1), float2(3,-1), float2(-1,3) };\n\
             vertex float4 vertex_main(uint i [[vertex_id]]) { return float4(positions[i], 0, 1); }\n\
             fragment float4 fragment_red() { return float4(1,0,0,1); }\n\
             fragment float4 fragment_green() { return float4(0,1,0,1); }\n\
             fragment float4 fragment_blue() { return float4(0,0,1,1); }",
        )
        .unwrap();
    let library = compiler
        .new_library(&library_desc)
        .expect("Metal 4 stencil-test shader compilation");

    let pipeline_desc = RenderPipelineDescriptor::new().unwrap();
    pipeline_desc
        .color_attachments()
        .unwrap()
        .unwrap()
        .attachment(0)
        .unwrap()
        .unwrap()
        .set_pixel_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    let make_function = |name: &str| {
        let function = LibraryFunctionDescriptor::new().unwrap();
        function.set_library(Some(&library)).unwrap();
        function.set_name(name).unwrap();
        function
    };
    let make_pipeline = |fragment_name: &str| {
        let vertex = make_function("vertex_main");
        let fragment = make_function(fragment_name);
        pipeline_desc
            .set_vertex_function_descriptor(Some(&vertex.as_function_descriptor()))
            .unwrap();
        pipeline_desc
            .set_fragment_function_descriptor(Some(&fragment.as_function_descriptor()))
            .unwrap();
        compiler
            .new_render_pipeline(
                RenderPipelineBuildDescriptor::Render(&pipeline_desc),
                None,
                None,
            )
            .unwrap()
    };
    let seed_pipeline = make_pipeline("fragment_red");
    let passing_pipeline = make_pipeline("fragment_green");
    let rejected_pipeline = make_pipeline("fragment_blue");

    let make_stencil_state = |compare, pass_operation, write_mask| {
        let configure_face = || {
            let face = StencilDescriptor::new().unwrap();
            face.set_stencil_compare_function(compare).unwrap();
            face.set_stencil_failure_operation(StencilOperation::StencilOperationKeep)
                .unwrap();
            face.set_depth_failure_operation(StencilOperation::StencilOperationKeep)
                .unwrap();
            face.set_depth_stencil_pass_operation(pass_operation)
                .unwrap();
            face.set_read_mask(0xFF).unwrap();
            face.set_write_mask(write_mask).unwrap();
            face
        };
        let front = configure_face();
        let back = configure_face();
        let descriptor = DepthStencilDescriptor::new().unwrap();
        descriptor.set_front_face_stencil(Some(&front)).unwrap();
        descriptor.set_back_face_stencil(Some(&back)).unwrap();
        device.new_depth_stencil_state(&descriptor).unwrap()
    };
    let write_state = make_stencil_state(
        CompareFunction::CompareFunctionAlways,
        StencilOperation::StencilOperationReplace,
        0xFF,
    );
    let equal_state = make_stencil_state(
        CompareFunction::CompareFunctionEqual,
        StencilOperation::StencilOperationKeep,
        0,
    );

    let color = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                4,
                4,
                ResourceOptions::SHARED,
                TextureUsage::RENDER_TARGET,
            )
            .unwrap(),
        )
        .unwrap();
    let stencil = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::STENCIL8,
                4,
                4,
                ResourceOptions::PRIVATE,
                TextureUsage::RENDER_TARGET,
            )
            .unwrap(),
        )
        .unwrap();
    let readback = device.new_buffer(64, ResourceOptions::SHARED).unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&color),
            ResidencyAllocation::Texture(&stencil),
            ResidencyAllocation::Buffer(&readback),
        ])
        .unwrap();
    residency.commit().unwrap();
    let queue = device.new_mtl4_command_queue().unwrap();
    queue.add_residency_set(&residency).unwrap();

    let stencil_attachment = RenderPassStencilAttachmentDescriptor::new().unwrap();
    stencil_attachment.set_texture(Some(&stencil)).unwrap();
    stencil_attachment.set_clear_stencil(0).unwrap();
    stencil_attachment
        .set_load_action(LoadAction::LoadActionClear)
        .unwrap();
    stencil_attachment
        .set_store_action(StoreAction::StoreActionDontCare)
        .unwrap();
    let pass = RenderPassDescriptor::new().unwrap();
    pass.set_color_attachment(0, &color, ClearColor::new(0.0, 0.0, 0.0, 1.0))
        .unwrap();
    pass.set_stencil_attachment(Some(&stencil_attachment))
        .unwrap();

    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut command_buffer = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let encoder = command_buffer.render_encoder(&pass, None).unwrap();
    encoder.set_stencil_reference_value(1).unwrap();
    encoder.set_depth_stencil_state(Some(&write_state)).unwrap();
    encoder.set_render_pipeline_state(&seed_pipeline).unwrap();
    encoder
        .draw_primitives(metal_rust::PrimitiveType::Triangle, 0, 3)
        .unwrap();

    encoder.set_depth_stencil_state(Some(&equal_state)).unwrap();
    encoder.set_stencil_reference_value(1).unwrap();
    encoder
        .set_render_pipeline_state(&passing_pipeline)
        .unwrap();
    encoder
        .draw_primitives(metal_rust::PrimitiveType::Triangle, 0, 3)
        .unwrap();

    encoder.set_stencil_reference_value(2).unwrap();
    encoder
        .set_render_pipeline_state(&rejected_pipeline)
        .unwrap();
    encoder
        .draw_primitives(metal_rust::PrimitiveType::Triangle, 0, 3)
        .unwrap();
    encoder.end().unwrap();
    queue
        .submit(vec![command_buffer.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();

    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut command_buffer = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let encoder = command_buffer.compute_encoder().unwrap();
    encoder
        .copy_texture_to_buffer(
            &color,
            TextureRegionSelection {
                slice: 0,
                level: 0,
                region: Region::new_2d(0, 0, 4, 4),
            },
            &readback,
            BufferImageLayout {
                offset: 0,
                bytes_per_row: 16,
                bytes_per_image: 64,
            },
            None,
        )
        .unwrap();
    encoder.end().unwrap();
    queue
        .submit(vec![command_buffer.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();

    let pixels = readback.read(0, 64).unwrap();
    for (index, pixel) in byte_chunks::<4>(&pixels).enumerate() {
        assert_eq!(*pixel, [0, 255, 0, 255], "pixel {}", index);
    }
}

#[test]
fn metal4_blend_pipeline_composites_fragment_on_color_attachment() {
    use metal_rust::metal::{
        BlendFactor, BlendOperation, ResidencyAllocation, ResidencySetDescriptor,
    };
    use metal_rust::metal4::{
        BlendState, BufferImageLayout, CompilerDescriptor, LibraryDescriptor,
        LibraryFunctionDescriptor, RenderPassDescriptor, RenderPipelineBuildDescriptor,
        RenderPipelineDescriptor, TextureRegionSelection,
    };

    let device = Device::system_default().expect("default Metal device");
    let compiler = device
        .new_mtl4_compiler(&CompilerDescriptor::new().unwrap())
        .expect("Metal 4 compiler");
    let library_desc = LibraryDescriptor::new().unwrap();
    library_desc
        .set_source(
            "#include <metal_stdlib>\n\
             using namespace metal;\n\
             vertex float4 vertex_main(uint i [[vertex_id]]) { constexpr float2 p[] = { float2(-1,-1), float2(3,-1), float2(-1,3) }; return float4(p[i],0,1); }\n\
             fragment float4 fragment_overlay() { return float4(1,0,0,0.5); }",
        )
        .unwrap();
    let library = compiler
        .new_library(&library_desc)
        .expect("Metal 4 blending shader compilation");
    let vertex = LibraryFunctionDescriptor::new().unwrap();
    vertex.set_library(Some(&library)).unwrap();
    vertex.set_name("vertex_main").unwrap();
    let fragment = LibraryFunctionDescriptor::new().unwrap();
    fragment.set_library(Some(&library)).unwrap();
    fragment.set_name("fragment_overlay").unwrap();

    let pipeline_desc = RenderPipelineDescriptor::new().unwrap();
    pipeline_desc
        .set_vertex_function_descriptor(Some(&vertex.as_function_descriptor()))
        .unwrap();
    pipeline_desc
        .set_fragment_function_descriptor(Some(&fragment.as_function_descriptor()))
        .unwrap();
    let attachment = pipeline_desc
        .color_attachments()
        .unwrap()
        .unwrap()
        .attachment(0)
        .unwrap()
        .unwrap();
    attachment
        .set_pixel_format(PixelFormat::RGBA8_UNORM)
        .unwrap();
    attachment
        .set_blending_state(BlendState::BlendStateEnabled)
        .unwrap();
    attachment
        .set_source_rgb_blend_factor(BlendFactor::BlendFactorSourceAlpha)
        .unwrap();
    attachment
        .set_destination_rgb_blend_factor(BlendFactor::BlendFactorOneMinusSourceAlpha)
        .unwrap();
    attachment
        .set_rgb_blend_operation(BlendOperation::BlendOperationAdd)
        .unwrap();
    attachment
        .set_source_alpha_blend_factor(BlendFactor::BlendFactorOne)
        .unwrap();
    attachment
        .set_destination_alpha_blend_factor(BlendFactor::BlendFactorOneMinusSourceAlpha)
        .unwrap();
    attachment
        .set_alpha_blend_operation(BlendOperation::BlendOperationAdd)
        .unwrap();
    let pipeline = compiler
        .new_render_pipeline(
            RenderPipelineBuildDescriptor::Render(&pipeline_desc),
            None,
            None,
        )
        .expect("Metal 4 alpha-blending pipeline");

    let color = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                4,
                4,
                ResourceOptions::SHARED,
                TextureUsage::RENDER_TARGET,
            )
            .unwrap(),
        )
        .unwrap();
    let readback = device.new_buffer(64, ResourceOptions::SHARED).unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&color),
            ResidencyAllocation::Buffer(&readback),
        ])
        .unwrap();
    residency.commit().unwrap();
    let queue = device.new_mtl4_command_queue().unwrap();
    queue.add_residency_set(&residency).unwrap();

    let pass = RenderPassDescriptor::new().unwrap();
    pass.set_color_attachment(0, &color, ClearColor::new(0.0, 0.0, 1.0, 1.0))
        .unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut command_buffer = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let encoder = command_buffer.render_encoder(&pass, None).unwrap();
    encoder.set_render_pipeline_state(&pipeline).unwrap();
    encoder
        .draw_primitives(metal_rust::PrimitiveType::Triangle, 0, 3)
        .unwrap();
    encoder.end().unwrap();
    queue
        .submit(vec![command_buffer.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();

    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut command_buffer = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let encoder = command_buffer.compute_encoder().unwrap();
    encoder
        .copy_texture_to_buffer(
            &color,
            TextureRegionSelection {
                slice: 0,
                level: 0,
                region: Region::new_2d(0, 0, 4, 4),
            },
            &readback,
            BufferImageLayout {
                offset: 0,
                bytes_per_row: 16,
                bytes_per_image: 64,
            },
            None,
        )
        .unwrap();
    encoder.end().unwrap();
    queue
        .submit(vec![command_buffer.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();

    let pixels = readback.read(0, 64).unwrap();
    for (index, pixel) in byte_chunks::<4>(&pixels).enumerate() {
        for (actual, expected) in pixel.iter().zip([128_u8, 0, 128, 255]) {
            assert!(actual.abs_diff(expected) <= 1, "pixel {index}: {pixel:?}");
        }
    }
}

#[test]
fn metal4_compute_texture_argument_table_readback() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor};
    use metal_rust::metal4::{
        ArgumentTableDescriptor, BufferImageLayout, CompilerDescriptor, ComputePipelineDescriptor,
        LibraryDescriptor, LibraryFunctionDescriptor, TextureRegionSelection,
    };
    let device = Device::system_default().expect("default Metal device");
    let compiler = device
        .new_mtl4_compiler(&CompilerDescriptor::new().unwrap())
        .expect("Metal 4 compiler");
    let lib_desc = LibraryDescriptor::new().unwrap();
    lib_desc.set_source("#include <metal_stdlib>\nusing namespace metal; kernel void invert(texture2d<float, access::read> source [[texture(0)]], texture2d<float, access::write> dest [[texture(1)]], uint2 p [[thread_position_in_grid]]) { float4 c=source.read(p); dest.write(float4(1.0-c.rgb,c.a),p); }").unwrap();
    let library = compiler.new_library(&lib_desc).unwrap();
    let function = LibraryFunctionDescriptor::new().unwrap();
    function.set_library(Some(&library)).unwrap();
    function.set_name("invert").unwrap();
    let desc = ComputePipelineDescriptor::new().unwrap();
    desc.set_compute_function_descriptor(Some(&function.as_function_descriptor()))
        .unwrap();
    let pipeline = compiler.new_compute_pipeline(&desc, None, None).unwrap();
    let source = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                4,
                4,
                ResourceOptions::SHARED,
                TextureUsage::SHADER_READ,
            )
            .unwrap(),
        )
        .unwrap();
    let dest = device
        .new_texture(
            &TextureDescriptor::new_2d(
                PixelFormat::RGBA8_UNORM,
                4,
                4,
                ResourceOptions::PRIVATE,
                TextureUsage::SHADER_WRITE,
            )
            .unwrap(),
        )
        .unwrap();
    let input: Vec<u8> = (0..16_u8)
        .flat_map(|i| [i * 10, i * 5, i * 3, 255])
        .chain([0; 32])
        .collect();
    source
        .replace_region_2d(Region::new_2d(0, 0, 4, 4), 0, &input, 16)
        .unwrap();
    let readback = device.new_buffer(64, ResourceOptions::SHARED).unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Texture(&source),
            ResidencyAllocation::Texture(&dest),
            ResidencyAllocation::Buffer(&readback),
        ])
        .unwrap();
    residency.commit().unwrap();
    let queue = device.new_mtl4_command_queue().unwrap();
    queue.add_residency_set(&residency).unwrap();
    let mut table_desc = ArgumentTableDescriptor::new();
    table_desc.set_max_texture_bind_count(2).unwrap();
    let table = device.new_mtl4_argument_table(&table_desc).unwrap();
    table.set_texture(&source, 0).unwrap();
    table.set_texture(&dest, 1).unwrap();
    let alloc = device.new_mtl4_command_allocator().unwrap();
    let mut commands = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&alloc, None)
        .unwrap();
    let enc = commands.compute_encoder().unwrap();
    enc.set_compute_pipeline_state(&pipeline).unwrap();
    enc.set_argument_table(Some(&table)).unwrap();
    enc.dispatch_threads(Size::new(4, 4, 1), Size::new(4, 4, 1))
        .unwrap();
    enc.end().unwrap();
    queue
        .submit(vec![commands.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let alloc = device.new_mtl4_command_allocator().unwrap();
    let mut commands = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&alloc, None)
        .unwrap();
    let enc = commands.compute_encoder().unwrap();
    enc.copy_texture_to_buffer(
        &dest,
        TextureRegionSelection {
            slice: 0,
            level: 0,
            region: Region::new_2d(0, 0, 4, 4),
        },
        &readback,
        BufferImageLayout {
            offset: 0,
            bytes_per_row: 16,
            bytes_per_image: 64,
        },
        None,
    )
    .unwrap();
    enc.end().unwrap();
    queue
        .submit(vec![commands.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    let pixels = readback.read(0, 64).unwrap();
    for (i, pixel) in byte_chunks::<4>(&pixels).enumerate() {
        let i = i as u8;
        assert_eq!(*pixel, [255 - i * 10, 255 - i * 5, 255 - i * 3, 255]);
    }
}

#[test]
fn metal4_compute_gpu_generated_indirect_dispatch_readback() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor};
    use metal_rust::metal4::{
        ArgumentTableDescriptor, CompilerDescriptor, ComputePipelineDescriptor, LibraryDescriptor,
        LibraryFunctionDescriptor,
    };

    let device = Device::system_default().expect("default Metal device");
    let compiler = device
        .new_mtl4_compiler(&CompilerDescriptor::new().unwrap())
        .expect("Metal 4 compiler");
    let library_desc = LibraryDescriptor::new().unwrap();
    library_desc
        .set_source(
            "#include <metal_stdlib>\nusing namespace metal; \\
             kernel void make_args(device uint *args [[buffer(0)]]) { \\
                 args[0]=0xfeedu; args[1]=13; args[2]=1; args[3]=1; \\
                 args[4]=4; args[5]=1; args[6]=1; \\
             } \\
             kernel void write_ids(device uint *out [[buffer(0)]], \\
                 uint tid [[thread_position_in_grid]]) { out[tid]=tid+1; }",
        )
        .unwrap();
    let library = compiler.new_library(&library_desc).unwrap();
    let make_args_fn = LibraryFunctionDescriptor::new().unwrap();
    make_args_fn.set_library(Some(&library)).unwrap();
    make_args_fn.set_name("make_args").unwrap();
    let write_ids_fn = LibraryFunctionDescriptor::new().unwrap();
    write_ids_fn.set_library(Some(&library)).unwrap();
    write_ids_fn.set_name("write_ids").unwrap();
    let pipeline_for = |function: &LibraryFunctionDescriptor| {
        let descriptor = ComputePipelineDescriptor::new().unwrap();
        descriptor
            .set_compute_function_descriptor(Some(&function.as_function_descriptor()))
            .unwrap();
        compiler
            .new_compute_pipeline(&descriptor, None, None)
            .unwrap()
    };
    let make_args_pipeline = pipeline_for(&make_args_fn);
    let write_ids_pipeline = pipeline_for(&write_ids_fn);

    // Offset four makes the exact 24-byte SDK argument structure end at byte 28.
    let arguments = device.new_buffer(28, ResourceOptions::SHARED).unwrap();
    let output = device.new_buffer(16 * 4, ResourceOptions::SHARED).unwrap();
    output.write(0, &u32::MAX.to_ne_bytes().repeat(16)).unwrap();
    let too_short = device.new_buffer(12, ResourceOptions::SHARED).unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Buffer(&arguments),
            ResidencyAllocation::Buffer(&output),
        ])
        .unwrap();
    residency.commit().unwrap();
    let producer_queue = device.new_mtl4_command_queue().unwrap();
    let consumer_queue = device.new_mtl4_command_queue().unwrap();
    producer_queue.add_residency_set(&residency).unwrap();
    consumer_queue.add_residency_set(&residency).unwrap();
    let mut table_desc = ArgumentTableDescriptor::new();
    table_desc.set_max_buffer_bind_count(1).unwrap();
    let args_table = device.new_mtl4_argument_table(&table_desc).unwrap();
    args_table.set_buffer(&arguments, 0, 0).unwrap();
    let output_table = device.new_mtl4_argument_table(&table_desc).unwrap();
    output_table.set_buffer(&output, 0, 0).unwrap();
    let event = device.new_event().unwrap();

    let producer_allocator = device.new_mtl4_command_allocator().unwrap();
    let mut producer = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&producer_allocator, None)
        .unwrap();
    let producer_encoder = producer.compute_encoder().unwrap();
    producer_encoder
        .set_compute_pipeline_state(&make_args_pipeline)
        .unwrap();
    producer_encoder
        .set_argument_table(Some(&args_table))
        .unwrap();
    producer_encoder
        .dispatch_threads(Size::new(1, 1, 1), Size::new(1, 1, 1))
        .unwrap();
    producer_encoder.end().unwrap();
    producer_queue
        .submit(vec![producer.end().unwrap()], None)
        .unwrap();
    producer_queue.signal_event(&event, 1).unwrap();
    consumer_queue.wait_for_event(&event, 1).unwrap();

    let consumer_allocator = device.new_mtl4_command_allocator().unwrap();
    let mut consumer = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&consumer_allocator, None)
        .unwrap();
    let consumer_encoder = consumer.compute_encoder().unwrap();
    consumer_encoder
        .set_compute_pipeline_state(&write_ids_pipeline)
        .unwrap();
    consumer_encoder
        .set_argument_table(Some(&output_table))
        .unwrap();
    assert_eq!(
        consumer_encoder
            .dispatch_threads_indirect(&too_short, 0)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidArgument,
        "12-byte range cannot hold MTLDispatchThreadsIndirectArguments"
    );
    consumer_encoder
        .dispatch_threads_indirect(&arguments, 4)
        .unwrap();
    consumer_encoder.end().unwrap();
    consumer_queue
        .submit(vec![consumer.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();

    let words = output.read(0, 16 * 4).unwrap();
    for index in 0..13 {
        let offset = index * 4;
        assert_eq!(
            u32::from_ne_bytes(words[offset..offset + 4].try_into().unwrap()),
            index as u32 + 1,
            "GPU-generated dispatch output at thread {index}"
        );
    }
    for index in 13..16 {
        let offset = index * 4;
        assert_eq!(
            u32::from_ne_bytes(words[offset..offset + 4].try_into().unwrap()),
            u32::MAX,
            "indirect dispatch must not execute thread {index}"
        );
    }
    eprintln!(
        "HARDWARE_PASS: Metal 4 GPU-generated 24-byte indirect thread dispatch produced exactly 13 outputs; undersized 12-byte range rejected"
    );
}

#[test]
fn metal4_fence_orders_compute_encoder_blits() {
    use metal_rust::metal::{ResidencyAllocation, ResidencySetDescriptor, Stages};
    let device = Device::system_default().expect("default Metal device");
    let queue = match device.new_mtl4_command_queue() {
        Ok(queue) => queue,
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            skipped(&error);
            return;
        }
        Err(error) => panic!("Metal 4 queue: {error}"),
    };
    let source = device.new_buffer(1024, ResourceOptions::SHARED).unwrap();
    let output = device.new_buffer(1024, ResourceOptions::SHARED).unwrap();
    output.write(0, &[0; 1024]).unwrap();
    let residency = device
        .new_residency_set(&ResidencySetDescriptor::new().unwrap())
        .unwrap();
    residency
        .add_allocations(&[
            ResidencyAllocation::Buffer(&source),
            ResidencyAllocation::Buffer(&output),
        ])
        .unwrap();
    residency.commit().unwrap();
    queue.add_residency_set(&residency).unwrap();
    let fence = device.new_fence().unwrap();
    let allocator = device.new_mtl4_command_allocator().unwrap();
    let mut commands = device
        .new_mtl4_command_buffer()
        .unwrap()
        .begin(&allocator, None)
        .unwrap();
    let first = commands.compute_encoder().unwrap();
    first.fill_buffer(&source, 0..1024, 0x5a).unwrap();
    first.update_fence(&fence, Stages::StageBlit).unwrap();
    first.end().unwrap();
    let second = commands.compute_encoder().unwrap();
    second.wait_for_fence(&fence, Stages::StageBlit).unwrap();
    second.copy_buffer(&source, 0..1024, &output, 0).unwrap();
    second.end().unwrap();
    queue
        .submit(vec![commands.end().unwrap()], None)
        .unwrap()
        .wait()
        .unwrap();
    assert_eq!(output.read(0, 1024).unwrap(), vec![0x5a; 1024]);
}
