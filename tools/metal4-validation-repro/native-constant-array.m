#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        BOOL icbSupport = argc > 1 && strcmp(argv[1], "icb") == 0;
        id<MTLDevice> device = MTLCreateSystemDefaultDevice();
        NSError *error = nil;
        id<MTL4Compiler> compiler = [device newCompilerWithDescriptor:[MTL4CompilerDescriptor new] error:&error];
        if (!compiler) { NSLog(@"compiler: %@", error); return 2; }
        MTL4LibraryDescriptor *libraryDesc = [MTL4LibraryDescriptor new];
        libraryDesc.source = @"#include <metal_stdlib>\n"
            "using namespace metal;\n"
            "struct Out { float4 position [[position]]; uint viewport [[viewport_array_index]]; float4 color; };\n"
            "constant float2 positions[] = { float2(-1,-1), float2(3,-1), float2(-1,3) };\n"
            "vertex Out vs(uint i [[vertex_id]], uint instance [[instance_id]]) { Out o; o.position = float4(positions[i],0,1); o.viewport = instance; o.color = instance == 0 ? float4(0,1,0,1) : float4(1,0,0,1); return o; }\n"
            "fragment float4 fs(Out in [[stage_in]]) { return in.color; }\n";
        id<MTLLibrary> library = [compiler newLibraryWithDescriptor:libraryDesc error:&error];
        if (!library) { NSLog(@"library: %@", error); return 2; }
        MTL4LibraryFunctionDescriptor *vs = [MTL4LibraryFunctionDescriptor new]; vs.library = library; vs.name = @"vs";
        MTL4LibraryFunctionDescriptor *fs = [MTL4LibraryFunctionDescriptor new]; fs.library = library; fs.name = @"fs";
        MTL4RenderPipelineDescriptor *pipelineDesc = [MTL4RenderPipelineDescriptor new];
        pipelineDesc.label = @"native-constant-array";
        pipelineDesc.vertexFunctionDescriptor = vs;
        pipelineDesc.fragmentFunctionDescriptor = fs;
        pipelineDesc.colorAttachments[0].pixelFormat = MTLPixelFormatRGBA8Unorm;
        pipelineDesc.supportIndirectCommandBuffers = icbSupport ? MTL4IndirectCommandBufferSupportStateEnabled : MTL4IndirectCommandBufferSupportStateDisabled;
        id<MTLRenderPipelineState> pipeline = [compiler newRenderPipelineStateWithDescriptor:pipelineDesc compilerTaskOptions:nil error:&error];
        if (!pipeline) { NSLog(@"pipeline: %@", error); return 2; }
        MTLTextureDescriptor *td = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm width:4 height:4 mipmapped:NO];
        td.storageMode = MTLStorageModeShared; td.usage = MTLTextureUsageRenderTarget;
        id<MTLTexture> target = [device newTextureWithDescriptor:td];
        uint16_t vertices[] = {0, 1, 2};
        id<MTLBuffer> indices = [device newBufferWithBytes:vertices length:sizeof(vertices) options:MTLResourceStorageModeShared];
        id<MTLResidencySet> residency = [device newResidencySetWithDescriptor:[MTLResidencySetDescriptor new] error:&error];
        if (!residency) { NSLog(@"residency: %@", error); return 2; }
        [residency addAllocation:target]; [residency addAllocation:indices]; [residency commit];
        id<MTL4CommandQueue> queue = [device newMTL4CommandQueue]; [queue addResidencySet:residency];
        id<MTL4CommandAllocator> allocator = [device newCommandAllocator];
        id<MTL4CommandBuffer> command = [device newCommandBuffer];
        [command beginCommandBufferWithAllocator:allocator];
        MTL4RenderPassDescriptor *pass = [MTL4RenderPassDescriptor new];
        pass.colorAttachments[0].texture = target;
        pass.colorAttachments[0].loadAction = MTLLoadActionClear;
        pass.colorAttachments[0].storeAction = MTLStoreActionStore;
        pass.colorAttachments[0].clearColor = MTLClearColorMake(0,0,0,1);
        id<MTL4RenderCommandEncoder> encoder = [command renderCommandEncoderWithDescriptor:pass];
        encoder.label = @"native indexed draw";
        [encoder setRenderPipelineState:pipeline];
        MTLViewport viewports[] = {{0,0,2,4,0,1}, {2,0,2,4,0,1}};
        MTLScissorRect scissors[] = {{0,0,2,4}, {2,0,2,4}};
        [encoder setViewports:viewports count:2]; [encoder setScissorRects:scissors count:2];
        [encoder drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:3 indexType:MTLIndexTypeUInt16 indexBuffer:indices.gpuAddress indexBufferLength:sizeof(vertices) instanceCount:1 baseVertex:0 baseInstance:1];
        [encoder endEncoding]; [command endCommandBuffer];
        id<MTL4CommandBuffer> buffers[] = { command }; [queue commit:buffers count:1];
        id<MTLSharedEvent> done = [device newSharedEvent]; [queue signalEvent:done value:1];
        if (![done waitUntilSignaledValue:1 timeoutMS:10000]) { fprintf(stderr, "GPU timeout\n"); return 3; }
        uint8_t pixels[64] = {0}; [target getBytes:pixels bytesPerRow:16 fromRegion:MTLRegionMake2D(0,0,4,4) mipmapLevel:0];
        unsigned i = (1*4+3)*4;
        fprintf(stderr, "NATIVE_RESULT icb=%d pixel=%u,%u,%u,%u\n", icbSupport, pixels[i],pixels[i+1],pixels[i+2],pixels[i+3]);
        return pixels[i] == 255 && pixels[i+1] == 0 && pixels[i+2] == 0 && pixels[i+3] == 255 ? 0 : 1;
    }
}
