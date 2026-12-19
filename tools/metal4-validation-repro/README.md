# Metal 4 constant-array validation comparison

This native Objective-C program uses Apple Metal directly; it does not link Metal-Rust. It compiles one vertex shader that indexes a program-scope `constant` array, draws an indexed triangle directly, waits for a Metal shared event, and checks a texture pixel. The `icb` argument changes only `MTL4RenderPipelineDescriptor.supportIndirectCommandBuffers` from Disabled to Enabled; no indirect command buffer is executed.

Build on macOS with an SDK exposing Metal 4:

```sh
xcrun clang -fobjc-arc -fblocks -framework Foundation -framework Metal \
  native-constant-array.m -o /tmp/native-constant-array
```

Run the control and experimental pipeline with API and shader validation:

```sh
MTL_DEBUG_LAYER=1 MTL_SHADER_VALIDATION=1 MTL_SHADER_VALIDATION_REPORT_TO_STDERR=1 /tmp/native-constant-array
MTL_DEBUG_LAYER=1 MTL_SHADER_VALIDATION=1 MTL_SHADER_VALIDATION_REPORT_TO_STDERR=1 /tmp/native-constant-array icb
```

On the tested Apple M6, macOS 27.2.1 (26B131), Xcode 27.3 (27C47), the control rendered the expected red pixel. The ICB-capable pipeline returned a black pixel while Shader Validation reported an invalid device/constant load at `positions[i]`. With API validation alone, the same ICB-capable pipeline rendered the expected red pixel. Disabling only global-memory instrumentation also changed the result to red; that is a diagnostic observation and does not establish validity of the failing configuration.

The observation reproduces without Metal-Rust, but does not determine whether the cause is application usage, the compiler, driver, or validation tooling. Run the second command only when investigating the validation failure; its nonzero exit is expected on the tested system.
