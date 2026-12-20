#!/usr/bin/env python3
"""Run safe_api tests individually and save explicit hardware outcomes as JSON."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
PROCESS_TIMEOUT_SECONDS = 60
GENERATED_HARDWARE_REPORT_PATHS = ('tools/metal4-window-smoke/target/',)

# Only declarations explicitly exercised by these scenarios are marked. A
# passing scenario does not prove every input or all devices for that API.
EXERCISED = {
    'metal::Device::new_indirect_command_buffer': 'metal4_gpu_generated_indirect_command_buffer_range_draws_selected_command',
    'metal::IndirectCommandBufferDescriptor::set_command_types': 'metal4_gpu_generated_indirect_command_buffer_range_draws_selected_command',
    'metal::IndirectCommandBuffer::with_indirect_render_command': 'metal4_gpu_generated_indirect_command_buffer_range_draws_selected_command',
    'metal::IndirectRenderCommandRecording::set_render_pipeline_state': 'metal4_gpu_generated_indirect_command_buffer_range_draws_selected_command',
    'metal::IndirectRenderCommandRecording::draw_indexed_primitives': 'metal4_gpu_generated_indirect_command_buffer_range_draws_selected_command',
    'metal::ResidencySet::add_allocations': 'metal4_gpu_generated_indirect_command_buffer_range_draws_selected_command',
    'metal::ResidencySet::commit': 'metal4_gpu_generated_indirect_command_buffer_range_draws_selected_command',
    'metal4::IndirectCommandBufferSupportState': 'metal4_gpu_generated_indirect_command_buffer_range_draws_selected_command',
    'metal4::RenderPipelineDescriptor::set_support_indirect_command_buffers': 'metal4_gpu_generated_indirect_command_buffer_range_draws_selected_command',
    'metal4::RecordingRenderEncoder::execute_commands_indirect': 'metal4_gpu_generated_indirect_command_buffer_range_draws_selected_command',
    'metal4::ArgumentTable::set_buffer': 'metal4_cross_queue_compute_to_indirect_render',
    'metal4::ArgumentTableDescriptor::set_max_buffer_bind_count': 'metal4_compiler_render_triangle_readback',
    'metal4::ArgumentTable::set_texture': 'metal4_compute_texture_argument_table_readback',
    'metal4::ArgumentTableDescriptor::set_max_texture_bind_count': 'metal4_compute_texture_argument_table_readback',
    'metal4::ComputePipelineDescriptor::set_compute_function_descriptor': 'metal4_compiler_render_triangle_readback',
    'metal4::CommandQueue::signal_event': 'metal4_cross_queue_compute_to_indirect_render',
    'metal4::CommandQueue::wait_for_event': 'metal4_cross_queue_compute_to_indirect_render',
    'metal4::CommandQueue::add_residency_set': 'metal4_cross_queue_compute_to_indirect_render',
    'metal4::CommandQueue::signal_drawable': 'metal4_drawable_smoke',
    'metal4::CommandQueue::wait_for_drawable': 'metal4_drawable_smoke',
    'metal4::RecordingCommandBuffer::compute_encoder': 'metal4_compiler_render_triangle_readback',
    'metal4::RecordingCommandBuffer::end': 'metal4_compiler_render_triangle_readback',
    'metal4::RecordingComputeEncoder::set_argument_table': 'metal4_cross_queue_compute_to_indirect_render',
    'metal4::RecordingComputeEncoder::set_compute_pipeline_state': 'metal4_cross_queue_compute_to_indirect_render',
    'metal4::RecordingComputeEncoder::dispatch_threads': 'metal4_cross_queue_compute_to_indirect_render',
    'metal4::RecordingComputeEncoder::dispatch_threads_indirect': 'metal4_compute_gpu_generated_indirect_dispatch_readback',
    'metal4::RecordingComputeEncoder::copy_buffer': 'metal4_compute_argument_table_and_event_handoff',
    'metal4::RecordingComputeEncoder::fill_buffer': 'metal4_fence_orders_compute_encoder_blits',
    'metal4::RecordingComputeEncoder::update_fence': 'metal4_compiler_render_triangle_readback',
    'metal4::RecordingComputeEncoder::wait_for_fence': 'metal4_compiler_render_triangle_readback',
    'metal::Device::new_library_from_source': 'shader_pipeline_and_render_compute_encoders_smoke_when_available',
    'metal::Library::function': 'shader_pipeline_and_render_compute_encoders_smoke_when_available',
    'metal::Device::new_compute_pipeline': 'shader_pipeline_and_render_compute_encoders_smoke_when_available',
    'metal::Device::new_render_pipeline': 'shader_pipeline_and_render_compute_encoders_smoke_when_available',
    'metal::CommandBuffer::compute_encoder': 'shader_pipeline_and_render_compute_encoders_smoke_when_available',
    'metal::ComputeCommandEncoder::set_pipeline': 'shader_pipeline_and_render_compute_encoders_smoke_when_available',
    'metal::ComputeCommandEncoder::set_buffer': 'shader_pipeline_and_render_compute_encoders_smoke_when_available',
    'metal::ComputeCommandEncoder::dispatch_threads': 'shader_pipeline_and_render_compute_encoders_smoke_when_available',
    'metal::CommandBuffer::render_encoder': 'shader_pipeline_and_render_compute_encoders_smoke_when_available',
    'metal::RenderCommandEncoder::set_pipeline': 'shader_pipeline_and_render_compute_encoders_smoke_when_available',
    'metal::RenderCommandEncoder::set_viewport': 'shader_pipeline_and_render_compute_encoders_smoke_when_available',
    'metal::RenderCommandEncoder::draw_primitives': 'shader_pipeline_and_render_compute_encoders_smoke_when_available',
    'metal_fx::TemporalDenoisedScalerDescriptor::new_temporal_denoised_scaler': 'metal4fx_denoised_constant_image_readback',
    'metal4_fx::SpatialScaler::encode_to_command_buffer': 'metal4fx_spatial_constant_image_readback',
    'metal4_fx::TemporalScaler::encode_to_command_buffer': 'metal4fx_temporal_constant_image_readback',
    'metal4_fx::FrameInterpolator::encode_to_command_buffer': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_color_texture': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_prev_color_texture': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_depth_texture': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_motion_texture': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_motion_vector_scale_x': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_motion_vector_scale_y': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_delta_time': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_depth_reversed': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_near_plane': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_far_plane': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_field_of_view': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_aspect_ratio': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_output_texture': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::set_should_reset_history': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorDescriptor::set_input_width': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorDescriptor::set_input_height': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorDescriptor::set_output_width': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorDescriptor::set_output_height': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorDescriptor::set_color_texture_format': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorDescriptor::set_depth_texture_format': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorDescriptor::set_motion_texture_format': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorDescriptor::set_output_texture_format': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::input_width': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::input_height': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::output_width': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::output_height': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::color_texture_format': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::depth_texture_format': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::motion_texture_format': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::output_texture_format': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::color_texture_usage': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::depth_texture_usage': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::motion_texture_usage': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorBase::output_texture_usage': 'metal4fx_interpolator_motion_frame_readback',
    'metal::Texture::width': 'metal4fx_interpolator_motion_frame_readback',
    'metal::Texture::height': 'metal4fx_interpolator_motion_frame_readback',
    'metal::Texture::pixel_format': 'metal4fx_interpolator_motion_frame_readback',
    'metal::Texture::usage': 'metal4fx_interpolator_motion_frame_readback',
    'metal_fx::FrameInterpolatorDescriptor::scaler': 'metal4fx_interpolator_static_frames_readback',
    'metal_fx::FrameInterpolatorDescriptor::set_scaler': 'metal4fx_interpolator_static_frames_readback',
    'metal4_fx::TemporalDenoisedScaler::encode_to_command_buffer': 'metal4fx_denoised_constant_image_readback',
    'metal_fx::SpatialScalerDescriptor::supports_device': 'metalfx_spatial_constant_image_readback',
    'metal_fx::SpatialScalerDescriptor::new_scaler': 'metalfx_spatial_constant_image_readback',
    'metal_fx::SpatialScaler::set_textures': 'metalfx_spatial_constant_image_readback',
    'metal_fx::SpatialScaler::set_input_content_size': 'metalfx_spatial_constant_image_readback',
    'metal_fx::SpatialScaler::encode': 'metalfx_spatial_constant_image_readback',
    'metal_fx::TemporalScalerDescriptor::supports_device': 'metalfx_temporal_constant_image_readback',
    'metal_fx::TemporalScalerDescriptor::new_scaler': 'metalfx_temporal_constant_image_readback',
    'metal_fx::TemporalScaler::set_textures': 'metalfx_temporal_constant_image_readback',
    'metal_fx::TemporalScaler::textures': 'metalfx_temporal_constant_image_readback',
    'metal_fx::TemporalScaler::set_input_content_size': 'metalfx_temporal_constant_image_readback',
    'metal_fx::TemporalScaler::set_depth_reversed': 'metalfx_temporal_constant_image_readback',
    'metal_fx::TemporalScaler::encode': 'metalfx_temporal_constant_image_readback',
    'metal4::Compiler::new_library': 'metal4_compiler_render_triangle_readback',
    'metal4::LibraryDescriptor::set_source': 'metal4_compiler_render_triangle_readback',
    'metal4::LibraryFunctionDescriptor::set_library': 'metal4_compiler_render_triangle_readback',
    'metal4::LibraryFunctionDescriptor::set_name': 'metal4_compiler_render_triangle_readback',
    'metal4::RenderPipelineDescriptor::set_vertex_function_descriptor': 'metal4_compiler_render_triangle_readback',
    'metal4::RenderPipelineDescriptor::set_fragment_function_descriptor': 'metal4_compiler_render_triangle_readback',
    'metal4::RecordingRenderEncoder::set_render_pipeline_state': 'metal4_cross_queue_compute_to_indirect_render',
    'metal4::RecordingRenderEncoder::set_scissor_rects': 'metal4_compiler_render_triangle_readback',
    'metal4::RecordingRenderEncoder::set_viewports': 'metal4_compiler_render_triangle_readback',
    'metal4::RecordingRenderEncoder::draw_primitives': 'metal4_compiler_render_triangle_readback',
    'metal4::RecordingRenderEncoder::draw_indexed_primitives': 'metal4_compiler_render_triangle_readback',
    'metal4::RecordingRenderEncoder::draw_indexed_primitives_instanced': 'metal4_compiler_render_triangle_readback',
    'metal4::RecordingRenderEncoder::draw_primitives_indirect': 'metal4_cross_queue_compute_to_indirect_render',
    'metal4::RecordingRenderEncoder::draw_indexed_primitives_indirect': 'metal4_compiler_render_triangle_readback',
    'metal4::RecordingRenderEncoder::wait_for_fence': 'metal4_compiler_render_triangle_readback',
    'metal4::RecordingRenderEncoder::draw_primitives_instanced': 'metal4_compiler_render_triangle_readback',
    'metal4::RecordingRenderEncoder::draw_primitives_instanced_base_instance': 'metal4_compiler_render_triangle_readback',
    'metal4::RenderPassDescriptor::set_color_attachment': 'metal4_cross_queue_compute_to_indirect_render',
    'metal4::RenderPassDescriptor::set_depth_attachment': 'metal4_depth_test_keeps_nearest_fragment',
    'metal4::RecordingRenderEncoder::set_depth_stencil_state': 'metal4_depth_test_keeps_nearest_fragment',
    'metal::DepthStencilDescriptor::new': 'metal4_depth_test_keeps_nearest_fragment',
    'metal::DepthStencilDescriptor::set_depth_compare_function': 'metal4_depth_test_keeps_nearest_fragment',
    'metal::DepthStencilDescriptor::set_depth_write_enabled': 'metal4_depth_test_keeps_nearest_fragment',
    'metal::Device::new_depth_stencil_state': 'metal4_depth_test_keeps_nearest_fragment',
    'metal::RenderPassDepthAttachmentDescriptor::new': 'metal4_depth_test_keeps_nearest_fragment',
    'metal::RenderPassDepthAttachmentDescriptor::set_clear_depth': 'metal4_depth_test_keeps_nearest_fragment',
    'metal::RenderPassAttachmentDescriptor::set_load_action': 'metal4_depth_test_keeps_nearest_fragment',
    'metal::RenderPassAttachmentDescriptor::set_store_action': 'metal4_depth_test_keeps_nearest_fragment',
    'metal::RenderPassAttachmentDescriptor::set_texture': 'metal4_depth_test_keeps_nearest_fragment',
    'metal::PixelFormat::PixelFormatStencil8': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal4::RenderPassDescriptor::set_stencil_attachment': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal4::RecordingRenderEncoder::set_stencil_reference_value': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal::StencilDescriptor::new': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal::StencilDescriptor::set_stencil_compare_function': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal::StencilDescriptor::set_stencil_failure_operation': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal::StencilDescriptor::set_depth_failure_operation': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal::StencilDescriptor::set_depth_stencil_pass_operation': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal::StencilDescriptor::set_read_mask': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal::StencilDescriptor::set_write_mask': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal::DepthStencilDescriptor::set_front_face_stencil': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal::DepthStencilDescriptor::set_back_face_stencil': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal::RenderPassStencilAttachmentDescriptor::new': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal::RenderPassStencilAttachmentDescriptor::set_clear_stencil': 'metal4_stencil_test_uses_attachment_and_reference_value',
    'metal4::RenderPipelineColorAttachmentDescriptor::set_pixel_format': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal4::RenderPipelineColorAttachmentDescriptor::set_blending_state': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal4::RenderPipelineColorAttachmentDescriptor::set_source_rgb_blend_factor': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal4::RenderPipelineColorAttachmentDescriptor::set_destination_rgb_blend_factor': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal4::RenderPipelineColorAttachmentDescriptor::set_rgb_blend_operation': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal4::RenderPipelineColorAttachmentDescriptor::set_source_alpha_blend_factor': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal4::RenderPipelineColorAttachmentDescriptor::set_destination_alpha_blend_factor': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal4::RenderPipelineColorAttachmentDescriptor::set_alpha_blend_operation': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal4::BlendState::BlendStateEnabled': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal::BlendFactor::BlendFactorOne': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal::BlendFactor::BlendFactorOneMinusSourceAlpha': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal::BlendFactor::BlendFactorSourceAlpha': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal::BlendOperation::BlendOperationAdd': 'metal4_blend_pipeline_composites_fragment_on_color_attachment',
    'metal::CommandBuffer::commit': 'main_thread_legacy_drawable_presentation',
    'metal::CommandBuffer::present_drawable': 'main_thread_legacy_drawable_presentation',
    'metal::Device::new_command_queue': 'main_thread_legacy_drawable_presentation',
    'quartz_core::Layer': 'metal_layer_main_thread_creation',
    'quartz_core::Layer::device': 'metal_layer_properties_round_trip',
    'quartz_core::Layer::set_device': 'metal_layer_properties_round_trip',
    'quartz_core::Layer::pixel_format': 'metal_layer_properties_round_trip',
    'quartz_core::Layer::set_pixel_format': 'metal_layer_properties_round_trip',
    'quartz_core::Layer::framebuffer_only': 'metal_layer_properties_round_trip',
    'quartz_core::Layer::set_framebuffer_only': 'metal_layer_properties_round_trip',
    'quartz_core::Layer::drawable_size': 'metal_layer_properties_round_trip',
    'quartz_core::Layer::set_drawable_size': 'metal_layer_properties_round_trip',
    'quartz_core::Layer::maximum_drawable_count': 'metal_layer_properties_round_trip',
    'quartz_core::Layer::set_maximum_drawable_count': 'metal_layer_properties_round_trip',
    'quartz_core::Layer::display_sync_enabled': 'metal_layer_properties_round_trip',
    'quartz_core::Layer::set_display_sync_enabled': 'metal_layer_properties_round_trip',
    'quartz_core::Drawable': 'metal4_window_pixels_visible',
    'quartz_core::Drawable::texture': 'metal4_window_pixels_visible',
}

PARTIAL_SCENARIO_PASS_MARKERS = {
    'metal4fx_interpolator_motion_frame_readback': (
        'HARDWARE_PASS: MetalFX interpolator input/output dimensions, formats, '
        'and required texture usages match bound textures',
        'HARDWARE_PASS: reverse-Z enabled; foreground depth=1.0 and background '
        'depth=0.0 verified by Metal 4 texture readback',
    ),
}

PARTIAL_SCENARIO_PASS_DECLARATIONS = {
    'metal_fx::FrameInterpolatorDescriptor::set_input_width',
    'metal_fx::FrameInterpolatorDescriptor::set_input_height',
    'metal_fx::FrameInterpolatorDescriptor::set_output_width',
    'metal_fx::FrameInterpolatorDescriptor::set_output_height',
    'metal_fx::FrameInterpolatorDescriptor::set_color_texture_format',
    'metal_fx::FrameInterpolatorDescriptor::set_depth_texture_format',
    'metal_fx::FrameInterpolatorDescriptor::set_motion_texture_format',
    'metal_fx::FrameInterpolatorDescriptor::set_output_texture_format',
    'metal_fx::FrameInterpolatorBase::input_width',
    'metal_fx::FrameInterpolatorBase::input_height',
    'metal_fx::FrameInterpolatorBase::output_width',
    'metal_fx::FrameInterpolatorBase::output_height',
    'metal_fx::FrameInterpolatorBase::color_texture_format',
    'metal_fx::FrameInterpolatorBase::depth_texture_format',
    'metal_fx::FrameInterpolatorBase::motion_texture_format',
    'metal_fx::FrameInterpolatorBase::output_texture_format',
    'metal_fx::FrameInterpolatorBase::color_texture_usage',
    'metal_fx::FrameInterpolatorBase::depth_texture_usage',
    'metal_fx::FrameInterpolatorBase::motion_texture_usage',
    'metal_fx::FrameInterpolatorBase::output_texture_usage',
    'metal_fx::FrameInterpolatorBase::set_depth_reversed',
    'metal::Texture::width',
    'metal::Texture::height',
    'metal::Texture::pixel_format',
    'metal::Texture::usage',
}


def run(*args):
    try:
        return subprocess.run(args, cwd=ROOT, text=True, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, env=os.environ.copy(),
                              timeout=PROCESS_TIMEOUT_SECONDS)
    except subprocess.TimeoutExpired as error:
        output = error.stdout or b''
        if isinstance(output, bytes):
            output = output.decode(errors='replace')
        return subprocess.CompletedProcess(args, 124, output + '\nTimed out after 60 seconds')


def main():
    global PROCESS_TIMEOUT_SECONDS
    parser = argparse.ArgumentParser()
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--window', action='store_true', help='also verify window pixels and the presented-time callback')
    parser.add_argument('--timeout', type=int, default=60, help='per-process timeout in seconds')
    args = parser.parse_args()
    if args.timeout <= 0:
        parser.error('--timeout must be a positive number of seconds')
    PROCESS_TIMEOUT_SECONDS = args.timeout
    listing = run('cargo', 'test', '--test', 'safe_api', '--', '--list')
    if listing.returncode:
        print(listing.stdout, file=sys.stderr)
        return listing.returncode
    names = [line.removesuffix(': test') for line in listing.stdout.splitlines()
             if line.endswith(': test')]
    if not names:
        raise RuntimeError('no safe_api tests discovered')
    results = []
    for name in names:
        proc = run('cargo', 'test', '--test', 'safe_api', name, '--', '--exact', '--nocapture')
        reasons = [line.split('HARDWARE_SKIP:', 1)[1].strip()
                   for line in proc.stdout.splitlines() if 'HARDWARE_SKIP:' in line]
        partial_reasons = [line.split('HARDWARE_PARTIAL:', 1)[1].strip()
                           for line in proc.stdout.splitlines() if 'HARDWARE_PARTIAL:' in line]
        # Cargo exits successfully even when a filter selects zero tests.
        passed = '1 passed; 0 failed' in proc.stdout
        if proc.returncode or not passed:
            status = 'failed'
        elif partial_reasons:
            status = 'partial'
            reasons = partial_reasons
        elif reasons and any('HARDWARE_PASS:' in line for line in proc.stdout.splitlines()):
            status = 'passed_with_fallback'
        else:
            status = 'skipped' if reasons else 'passed'
        results.append({'test': name, 'status': status, 'reasons': reasons, 'output': proc.stdout})
        print(f'{status}: {name}' + (f' ({"; ".join(reasons)})' if reasons else ''), flush=True)
    capture = next((result for result in results if result['test'] == 'capture_session_is_runtime_gated'), None)
    if capture is not None:
        capture['test'] = 'capture_session_runtime_support'
    proc = run('cargo', 'run', '--example', 'metal4_drawable_smoke')
    status = 'failed' if proc.returncode else 'passed'
    results.append({'test': 'metal4_drawable_smoke', 'status': status, 'reasons': [], 'output': proc.stdout})
    print(f'{status}: metal4_drawable_smoke (offscreen layer; GPU completion)', flush=True)
    if args.window:
        proc = run('cargo', 'run', '--manifest-path', 'tools/metal4-window-smoke/Cargo.toml')
        status = 'failed' if proc.returncode else 'passed'
        reasons = [line for line in proc.stdout.splitlines()
                   if 'timed out' in line or 'failed:' in line or 'not found' in line
                   or 'presentedTime remained zero' in line or 'drawable content not found' in line]
        if proc.returncode and not reasons:
            reasons = [f'window test exited with status {proc.returncode}']
        output = proc.stdout
        layer_creation_passed = 'main-thread CAMetalLayer::new and pixel-format configuration passed' in output
        results.append({'test': 'metal_layer_main_thread_creation',
                        'status': 'passed' if layer_creation_passed else 'failed',
                        'reasons': [] if layer_creation_passed else ['main-thread layer smoke marker missing'],
                        'output': output})
        properties_passed = 'main-thread CAMetalLayer device, pixel format, framebuffer, drawable size/count, and display sync property round trips passed' in output
        results.append({'test': 'metal_layer_properties_round_trip',
                        'status': 'passed' if properties_passed else 'failed',
                        'reasons': [] if properties_passed else ['main-thread layer property checks did not complete'],
                        'output': output})
        legacy_drawable_passed = 'main-thread legacy CAMetalLayer drawable acquisition and presentation passed' in output
        results.append({'test': 'main_thread_legacy_drawable_presentation',
                        'status': 'passed' if legacy_drawable_passed else 'failed',
                        'reasons': [] if legacy_drawable_passed else ['legacy drawable presentation marker missing'],
                        'output': output})
        pixels_visible = 'matching pixels=' in output and any(
            int(line.split('matching pixels=')[-1].split()[0]) >= 100
            for line in output.splitlines() if 'matching pixels=' in line
        )
        results.append({'test': 'metal4_window_pixels_visible',
                        'status': 'passed' if pixels_visible else 'failed',
                        'reasons': [] if pixels_visible else ['window capture did not contain expected color'],
                        'output': output})
        time_passed = any('presented callback id=' in line
                          and float(line.rsplit('time=', 1)[1]) > 0
                          for line in output.splitlines()
                          if 'presented callback id=' in line and 'time=' in line)
        native_image = Path('/tmp/metal-native-reference.png')
        native_image.unlink(missing_ok=True)
        native = run('swift', 'tools/metal4-window-smoke/NativeReference.swift', '--metal4')
        native_line = next((line for line in native.stdout.splitlines()
                            if line.startswith('native frames=')), '')
        native_fields = dict(part.split('=', 1) for part in native_line.split()
                             if '=' in part)
        native_callbacks = int(native_fields.get('callbacks', '0'))
        native_nonzero_times = int(native_fields.get('nonzeroTimes', '0'))
        native_control_reproduced = (native.returncode == 0 and native_callbacks > 0
                               and native_nonzero_times < native_callbacks
                               and native_fields.get('visible') == 'true')
        native_image.unlink(missing_ok=True)
        output += '\nNATIVE_MTL4_CONTROL:\n' + native.stdout
        if native.returncode:
            output += f'\nNative MTL4 control exited with status {native.returncode}\n'
        presentation_status = ('passed' if time_passed else
                               'partial' if pixels_visible else 'failed')
        presentation_reasons = []
        if not time_passed and pixels_visible and native_control_reproduced:
            presentation_reasons.append(
                'some presentedTime callbacks were zero in both Metal-Rust and '
                f'native Metal 4 control ({native_nonzero_times}/{native_callbacks} '
                'native callbacks nonzero); presentedTime can be zero for skipped '
                'or not-yet-presented frames per the SDK; Rust window pixels were visible'
            )
        elif not time_passed:
            presentation_reasons.append(
                'drawable presentedTime was zero despite the presented callback'
                + ('; expected pixels were visible in the captured window' if pixels_visible else '')
            )
        results.append({'test': 'metal4_window_presented_time', 'status': presentation_status,
                        'reasons': presentation_reasons, 'output': output})
        print(f'{presentation_status}: metal4_window_presented_time; screen pixels visible={pixels_visible}', flush=True)
        if 'main-thread CAMetalLayer::new and pixel-format configuration passed' in output:
            for result in results:
                if result['test'] == 'metal_layer_is_owned_and_configurable_without_a_device' and result['status'] == 'skipped':
                    result['reasons'].append(
                        'test harness runs off the main thread; equivalent CAMetalLayer::new path passed in the main-thread window smoke'
                    )
                elif result['test'] == 'legacy_drawable_path_requires_main_thread' and result['status'] == 'skipped':
                    result['reasons'].append(
                        'test harness runs off the main thread; legacy and Metal 4 drawable acquisition/presentation passed in the main-thread window smoke'
                    )
    def system(*cmd):
        return run(*cmd).stdout.strip()
    working_tree = system('git', 'status', '--short')
    working_tree = '\n'.join(
        line for line in working_tree.splitlines()
        if not any(line[3:].startswith(path) for path in GENERATED_HARDWARE_REPORT_PATHS)
    )
    report = {'timestamp_utc': datetime.datetime.now(datetime.timezone.utc).isoformat(),
              'revision': system('git', 'rev-parse', 'HEAD'),
              'working_tree': working_tree,
              'os': system('sw_vers'), 'hardware': system('sysctl', '-n', 'machdep.cpu.brand_string'),
              'metal_validation': os.environ.get('MTL_DEBUG_LAYER', 'unset'),
              'process_timeout_seconds': PROCESS_TIMEOUT_SECONDS, 'results': results}
    changed = run('git', 'ls-files', '-m', '-o', '--exclude-standard', '-z').stdout.split('\0')
    report['changed_files_sha256'] = {
        name: hashlib.sha256((ROOT / name).read_bytes()).hexdigest()
        for name in changed
        if name and not name.startswith(GENERATED_HARDWARE_REPORT_PATHS)
        and (ROOT / name).is_file()
    }
    by_name = {result['test']: result for result in results}
    mappings = json.loads((ROOT / 'api/coverage.json').read_text())['mappings']
    report['declarations'] = {}
    for declaration, mapping in mappings.items():
        test = EXERCISED.get(mapping['rust'])
        outcome = by_name.get(test) if test else None
        subcheck_passed = bool(
            outcome
            and mapping['rust'] in PARTIAL_SCENARIO_PASS_DECLARATIONS
            and PARTIAL_SCENARIO_PASS_MARKERS.get(test)
            and all(marker in outcome['output']
                    for marker in PARTIAL_SCENARIO_PASS_MARKERS[test])
        )
        report['declarations'][declaration] = {
            'rust': mapping['rust'], 'test': test,
            # An exercised scenario is not an exhaustive proof of this API.
            'status': ('exercised_in_scenario' if outcome and (outcome['status'] == 'passed' or subcheck_passed)
                       else outcome['status'] if outcome else 'not_verified'),
        }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2, ensure_ascii=False) + '\n')
    return int(any(result['status'] == 'failed' for result in results))


if __name__ == '__main__':
    sys.exit(main())
