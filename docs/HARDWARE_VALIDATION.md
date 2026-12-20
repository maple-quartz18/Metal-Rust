# Hardware validation

## Metal 4 GPU-selected indirect render range — 2026-12-19

The `metal4_gpu_generated_indirect_command_buffer_range_draws_selected_command`
scenario builds two indexed render commands in an `MTLIndirectCommandBuffer`.
A Metal 4 compute dispatch reads four visibility patterns (`[0,1]`, `[1,0]`,
`[0,0]`, `[1,1]`), writes the matching
`MTLIndirectCommandBufferExecutionRange`, and a Metal 4 render encoder executes
that range from the same command buffer after a fence. Readback confirms the
rendered green/red viewports match each visibility pattern, including the empty
range. The test also confirms the safe encoder rejects a 7-byte range buffer
and accepts the API's 8-byte two-`u32` structure. The ICB is explicitly included
in the queue's residency set.

This verifies the Metal-Rust API primitive needed for GPU-selected indirect
draw ranges on Apple M6 with Metal API Validation enabled. It does not yet mean
Sunrise's terrain culling pass is using this path; the wgpu/renderer integration
is the next stage. The full `safe_api` suite also passes (36/36) with
`MTL_DEBUG_LAYER=1 cargo test --test safe_api`; this run caught a missing
render-to-compute fence in the first version of the test, which was added before
recording the passing result.

The API mapping ledger records source mappings, not proof of hardware behaviour.
`scripts/hardware-report.py` runs each `safe_api` scenario in a separate process,
records its output and any `HARDWARE_SKIP` reason, and associates only explicitly
mapped declarations with those scenarios. `exercised_in_scenario` means the
listed scenario completed; it is not an exhaustive guarantee for every argument,
GPU or OS version. Everything else remains `not_verified` unless the scenario
failed or was skipped. The JSON includes the revision, hashes of modified files,
OS, device and the Metal validation setting.

A scenario can emit `HARDWARE_PARTIAL:` when the GPU work completes and returns
readable output, but the output does not demonstrate the feature's expected
result. The report records the diagnostic as `partial` with the emitted reason.

Use an output directory and Cargo target directory on the desired volume:

```sh
export CARGO_TARGET_DIR=/path/to/metal-rust-test-target
MTL_DEBUG_LAYER=1 python3 scripts/hardware-report.py \
  --output "$CARGO_TARGET_DIR/hardware-report.json" \
  --timeout 60
```

`--timeout` applies to each Cargo and window-smoke subprocess. The selected
value is stored in the JSON report; values below one second are rejected.

Add `--window` to display a test window, capture the screen, check for the
rendered clear color, and separately check the drawable's
`addPresentedHandler` callback and `presentedTime`. Screen pixels and the
callback time are separate evidence: a captured frame with zero `presentedTime`
is recorded as visible pixels passed and timestamp failed. This option needs a
graphical session. The non-window drawable smoke test verifies GPU completion
and the presentation call, not on-screen presentation. The standalone
`tools/metal4-window-smoke/NativeReference.swift` is a native AppKit/Metal
control for diagnosing that distinction. Neither program creates a GPU trace.
The window smoke invokes `tools/metal4-window-smoke/CaptureWindow.swift` while
the window is still open. It finds the system window ID by title and captures
only that window, avoiding desktop-coordinate and Retina-scale assumptions.
An earlier Apple M6/macOS 27.2.1 diagnostic run recorded a 752x624 window image
with 33,857 sampled pixels matching the Metal 4 clear color. In that run, all
117 presented callbacks reported `presentedTime == 0`; a native AppKit/legacy
Metal control also captured the expected color but reported zero for all 39
callbacks. The current post-merge run is recorded below.

Additional presentation diagnostics on the same host:

- A Metal-Rust single-frame run produced one callback for drawable ID 0,
  `presentedTime == 0`, and a window-ID capture with the expected color.
- Native Metal immediate presentation produced 39 callbacks, all with a zero
  final timestamp; enabling `presentsWithTransaction` produced 32 callbacks,
  also with a zero final timestamp.
- Native Metal single-frame `presentAtTime(CACurrentMediaTime() + 0.25)` produced
  one callback for drawable ID 0 with a zero timestamp.
- Calling `MTLDrawable.present()` directly from a native Swift control produced
  one callback and a zero timestamp, matching command-buffer presentation.
- Toggling `CAMetalLayer.displaySyncEnabled` both on and off in native Swift and
  Metal-Rust window smokes left the result unchanged: expected pixels were
  visible and `presentedTime` was zero. The Rust smoke also verifies
  `Layer::with_device` and its pixel-format round trip on the main thread.

The post-merge run on revision `538fe1d` captured drawable ID 1, one callback,
zero `presentedTime`, and 33,857 matching window pixels. Subsequent runs
identified two validation defects: the Metal 4 smoke omitted the required
`MTL4CommandQueue.waitForDrawable` before submitting work targeting a drawable,
and the window checker compared color-managed screenshot bytes against linear
clear-color values. The smoke now waits before submit, captures after the
presented callback, and checks a broad green-channel range. The Metal 4 SDK
header requires the wait before committing command buffers targeting that
drawable; it returns immediately on the CPU and schedules display-side reuse
synchronization.

The native Swift control accepts `--drawable-present`, `--display-sync-on`,
and `--display-sync-off` for reproducing these comparisons. `presentedTime`
returns zero for frames that have not been presented or were skipped, so a zero
sample is not by itself a failed presentation. The window test records the
callback, timestamp, and captured pixels separately.

The main-thread window smoke also creates a `CAMetalLayer` with no device,
checks its initial device state and configures its pixel format before setting
the rendering device. It verifies device, pixel format, framebuffer-only,
drawable size/count, and display-sync property round trips. It also acquires and
presents a drawable through the legacy Metal command queue, then
renders/presents through Metal 4. This covers the main-thread-only layer and
drawable paths that libtest cannot exercise from its worker threads.
Capture-session startup is
reported separately for both SDK destinations. On this host,
`supportsDestination` returns `false` for GPU Trace documents and Xcode Developer
Tools; both start attempts return `MTLCaptureErrorDomain` code 1
(`MTLCaptureErrorNotSupported`) with `Capture layer is not inserted.`. The report
marks this scenario `skipped` with both capability results and native error
details, rather than treating every Metal error as an environment skip. A
destination that advertises support but fails to start is a test failure.

The latest candidate-worktree report (before commit),
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-drawable-wait-final-2026-12-17.json`,
contains **32 passed, 3 skipped, 1 partial** scenarios. It ran with
`MTL_DEBUG_LAYER=1` on the same Apple M6/macOS 27.2.1 host, from the source
revision recorded in the JSON with the five listed working-tree changes. The
main-thread Metal-Rust window test acquired and presented a drawable, received
one callback with nonzero `presentedTime`, and captured 136,332 sampled green
pixels. A native MTL4 control received 36 callbacks, 35 with nonzero
`presentedTime`, and also reported its window visible. Thus the earlier
all-zero timestamp and missed-pixel observations were not reproducible after
the wait and checker fixes. `presentedTime` remains a per-frame diagnostic,
not a mandatory nonzero invariant.

The remaining partial is the dynamic frame-interpolation result described
above (0/10 expected leading-edge samples; 10/10 current-only trailing-edge
samples). The three skips remain capture-runtime support and the two
worker-thread-only CAMetalLayer tests; equivalent layer and drawable flows
were exercised in the main-thread window process.

## M6 feature result record — 2026-12-17

The post-merge run used Apple M6, macOS 27.2.1 (build 26B131), and
`MTL_DEBUG_LAYER=1`, against revision `538fe1d41afeaae13389a67f9582f15e085ad10c`
(PR #16). Its JSON artifact is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-main-2026-12-17-pr16.json`.
The report records **31 passed, 3 skipped, 2 partial** scenarios. The API
ledger has 85 declarations exercised by a named scenario, 14 partial, and
5,127 not verified; a declaration mapped to a scenario is evidence of that
scenario only, not exhaustive API coverage.

| Feature | Real-device evidence | Result |
| --- | --- | --- |
| Metal 4 rendering | Runtime compiler triangle readback; render clear readback; window capture found 33,857 sampled pixels matching the expected clear color. | Passed |
| Metal 4 compute | Shader/pipeline dispatch smoke; argument-table texture output readback. | Passed |
| Synchronization | Residency and event handoff; fence ordering between compute and blit encoders. | Passed |
| Drawable acquisition and presentation | Main-thread legacy and Metal 4 drawable acquisition/present paths; offscreen GPU completion. | Passed for the exercised calls |
| On-screen presentation timestamp | Expected rendered pixels appear in the visible window, but `presentedTime` is zero. Native Swift controls also report zero on this host. | Partial; host/runtime cause unresolved |
| MetalFX spatial scaling | Legacy MetalFX and Metal 4 constant-image GPU output readbacks. | Passed for the exercised inputs |
| MetalFX temporal scaling | Legacy MetalFX constant-image readback; Metal 4 changing-frame readback with retained history. | Passed for the exercised inputs |
| MetalFX temporal denoising | Metal 4 checkerboard output readback and variance check. | Passed for the exercised input |
| MetalFX frame interpolation | Static-frame readback succeeds. The moving-bar test now runs two frames through the associated MTL4 temporal scaler, checks both scaled frames, seeds interpolator history, then encodes the previous/current pair with depth and motion vectors. Output is readable, but the expected midpoint is absent: 0/10 leading-edge pixels and 10/10 current-only trailing pixels. | Partial; dynamic interpolation not demonstrated |

The three skips are explicit environment constraints, not successful feature
tests: capture destinations are not supported by the installed capture runtime
(`supportsDestination=false`, `MTLCaptureError` code 1); two direct
`CAMetalLayer` tests run on libtest worker threads, while equivalent creation,
property round trips, drawable acquisition, and presentation pass in the
main-thread window process. The captured-window and native-reference results
are recorded above so that skipped worker-thread cases are not mistaken for
missing main-thread coverage.

These MetalFX cases do not establish image quality for arbitrary motion,
exposure, jitter, noise, or scene content. The initial dynamic interpolation
test associated a temporal scaler but did not pass the scaler's output frames
to the interpolator. The corrected scaler-to-interpolator path still returns
the current frame in the moving-bar check on this host; this records an
unresolved integration result, not proof of a MetalFX runtime defect.

After PR #18 merged, the corrected scenario was rerun on the same M6 host at
revision `c1749e896746fc5f539284b1d507a90c4d4ad489` with a clean working tree.
Its report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-scaled-interpolation-2026-12-17.json`.
Counts remain 31 passed, 3 skipped, and 2 partial. The temporal scaler
readbacks confirm the previous and current bars survive scaling at their
expected output positions; the subsequent interpolation output still matches
the current-only bar pattern.

Window handling requires a borrowed `raw_window_handle::WindowHandle`, held
while attaching the layer. Raw handles have no lifetime guarantee and are not
accepted by the safe interface. Test the library on other OS releases and GPU
families before generalising results from any one machine.

## Post-PR #20 interpolation binding audit — 2026-12-17

At base revision `8c477fc5b850439f4079a06e1782dc269eb3fdcf`, the
motion-frame scenario now checks the Metal resource IDs returned by the
interpolator for `depthTexture`, `motionTexture`, `outputTexture`,
`prevColorTexture`, and `colorTexture`. It also checks the assigned motion
vector scales and `shouldResetHistory` value. Those assertions pass on the M6
hardware, confirming that the Rust setters bind and retain the exact requested
resources and scalar settings. The generated output still matches the current
bar (`leading=0/10`, `trailing=10/10`), so dynamic interpolation remains
unverified.

An exploratory same-command-buffer attempt that supplied low-resolution color
inputs while associating the temporal scaler failed its independent scaler
output-position check; it was discarded. Removing the scaler association while
feeding separately verified scaled frames also left the output current-only.
Neither experiment identifies a MetalFX runtime defect. The latest complete
hardware report, including the binding assertions and the main-thread window
check, is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-interpolator-bindings-2026-12-17.json`.
It records 32 passed, 3 skipped with explicit reasons, and 1 partial.

## Current clean-main rerun — 2026-12-17

After PR #21 merged, the full hardware suite was rerun from clean revision
`49fff4a1967df27444875be72f99c7d5a50cba4d` on Apple M6 / macOS 27.2.1
(build 26B131), with `MTL_DEBUG_LAYER=1` and the main-thread window smoke
enabled. The working tree was clean. The JSON artifact is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-main-current-2026-12-17.json`.
It records **32 passed, 3 skipped, 1 partial** across 36 scenarios; 85 API
declarations were exercised by a named passing scenario, 14 map to the
partial interpolation scenario, and 5,127 remain unverified.

The window run again passed the legacy drawable path, Metal 4 drawable
presentation, visible-window pixel check (136,332 sampled pixels), and a
nonzero Metal 4 `presentedTime` callback. The native Metal 4 control reported
36 nonzero timestamps among 37 callbacks. The three skips are still explicit:
capture destinations report `supportsDestination=false`, while two direct
layer tests are constrained to libtest worker threads and their corresponding
main-thread paths pass in the window smoke.

The sole partial remains dynamic frame interpolation. The GPU output is
readable, but the moving-bar midpoint is not detected (`leading=0/10`,
`trailing=10/10`). A follow-up diagnostic gave every motion-texture pixel the
same coherent -10 input-pixel horizontal vector; this still produced the same
current-only output and was reverted. A native Metal 3 control using the same
synthetic motion case also produced the current frame only. These controls
make a Rust binding-only explanation less likely, but do not establish a
MetalFX runtime defect or demonstrate working dynamic interpolation. This
feature remains unverified beyond static-frame output and input/binding checks.

## Interpolator input contract verification — 2026-12-17

The dynamic interpolation scenario now reads the created interpolator's
input/output dimensions, pixel formats, and minimum texture-usage requirements,
then checks the bound color, depth, motion, and output textures against those
requirements. All of these checks pass on the M6 host. The frame still produces
the same current-only moving-bar result, so this verifies configuration
compatibility but does not change the interpolation result.

The hardware-report ledger now recognizes this passing subcheck separately
from the scenario's unresolved interpolation result. On source revision
`e3d5337b10314960aa43c6c10bf967d105fb7a31` with all three changed files hashed in
the report, 109 declarations were exercised in a passing scenario or passing
subcheck, 14 remain tied to the partial interpolation operation, and 5,103
remain unverified. The full M6 run still records 32 passed, 3 skipped, and 1
partial scenario. Its artifact is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-input-contract-2026-12-17.json`.

## Motion-vector coverage follow-up — 2026-12-17

On the same M6/macOS 27.2.1 host, the interpolation scenario was extended to
include the bright-pixel bounds and centroid for the middle output row. The
result is `x=60..=99`, centroid `79.5`, exactly the verified current-frame bar;
the expected midpoint span is `x=50..=89` after 2x scaling (input bar x=20..40
moving to x=30..50). The interpolator still returns a readable current-only
image.

The SDK contract in `MTLFXFrameInterpolator.h` confirms that a vector of -10
with scale 2 points a current-frame pixel back 20 output pixels to its prior
location. Repeating the test with that vector across the full motion texture,
instead of only over the moving object, produced the identical output bounds
and centroid. This rules out motion-field spatial coverage as the cause in this
synthetic test, but does not prove a MetalFX implementation defect. The next
useful comparison is an Apple sample or a renderer-generated color/depth/motion
set with matching camera transforms and jitter, rather than further guessing
at vector values.

After PR #23 merged, the same suite was rerun from clean main at
`c03a337295f645a3b192abdbb03081c98622db0f`. The post-merge artifact is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-main-after-pr23-2026-12-17.json`.
It confirms the input contract still passes with usage requirements
`color/depth/motion/output = 0x1/0x1/0x1/0x4` and actual bound usages
`0x7/0x7/0x7/0x7/0x7`; the dynamic result remains partial. The full run records
32 passed, 3 skipped, and 1 partial scenario on Apple M6, with a clean working
tree. On-screen window pixels and the Metal 4 presentation timestamp check
passed.

## Metal 4 indexed render verification — 2026-12-17

The MTL4 triangle readback now encodes both non-indexed and UInt16 indexed
draws into separate halves of a 4x4 target. The first half must read back
green from the non-indexed draw; the second must read back red from the
indexed draw. Every pixel matched on the M6 device, so an absent indexed draw
would fail independently of the non-indexed result. The report ledger now
marks `metal4::RecordingRenderEncoder::draw_indexed_primitives` as exercised.

After PR #25 merged, the full hardware report was rerun from clean main at
`52214fa80f5331c9ad48051d8c3cc7aa3a9d5be4`. Its artifact is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-main-after-pr25-2026-12-17.json`.
The run records 32 passed, 3 skipped, and 1 partial scenario; 110 declarations
were exercised in a passing scenario, 14 remain associated with the partial
dynamic interpolation path, and 5,102 remain unverified. Window pixel
visibility and the Metal 4 presented-time check passed. Dynamic frame
interpolation remains partial (`leading=0/10`, `trailing=10/10`).

## Metal 4 depth-test verification — 2026-12-17

Added a Metal 4 render-pass test with a `Depth32Float` attachment and a Less
depth state with writes enabled. It draws a far red triangle, a nearer green
triangle, then a middle-depth blue triangle over the same 4x4 target. Every
readback pixel is green: the near draw replaced the far draw, and the later
middle draw failed the depth comparison. This checks depth attachment setup,
depth-state binding, comparison, depth writes, and resulting color output on
the Apple M6 device.

The installed macOS 27.3 SDK's `MTL4RenderPipelineDescriptor` has no
`depthAttachmentPixelFormat` property; the test configures the MTL4 render-pass
depth attachment and state directly. The legacy `MTLRenderPipelineDescriptor`
property is not used to infer or emulate an MTL4 API.

After PR #27 merged, the full hardware report was rerun with Metal API
Validation enabled from clean main revision
`95ba4e7f5bc9b852415ee0acd00df95291f39c79`. It passed 33
scenarios, skipped 3 with explicit runtime/thread reasons, and marked dynamic
frame interpolation partial. The API ledger reports 123 declarations
exercised, 14 associated with the partial interpolation path, and 5,089 not
verified. Window pixels and the presented-time check passed. The report
artifact is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-main-after-pr27-2026-12-17.json`.

## Metal 4 stencil-test verification — 2026-12-17

Added the safe `PixelFormat::STENCIL8` constant, then tested a private stencil
attachment in an MTL4 render pass. A first draw writes reference value 1 using
the Replace operation. An Equal state then admits the matching green draw;
changing the encoder reference to 2 rejects the later blue draw. All pixels
read back green on Apple M6, covering stencil clear, attachment binding,
front/back descriptor setup, reference updates, comparison, and write masks.

After PR #28 merged, the full hardware report was rerun with Metal API
Validation enabled from clean main revision
`454ce37440be663bb3c055b28e52e4b74a585952`. It records 34 passed, 3 skipped
with explicit reasons, and the existing dynamic MetalFX interpolation partial.
The ledger reports 139 declarations exercised, 14 associated with the partial
interpolation path, and 5,073 unverified. Window pixels and presented-time
validation passed. The report artifact is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-main-after-pr28-2026-12-17.json`.

## Metal 4 alpha-blending verification — 2026-12-17

Added an MTL4 render pipeline with blending enabled and explicit RGB/alpha
factors and Add operations. The pass clears the target blue, then draws a
half-alpha red triangle. All 16 readback pixels are approximately
`(128, 0, 128, 255)`, proving source-alpha blending combined the source and
destination colors. Metal API Validation was enabled for this M6 run.

After PR #29 merged, the full hardware report was rerun with Metal API
Validation enabled from clean main revision
`facbc700481930faf609d560cd0250d2df615092`. The hardware ledger marks 13
blend-related declarations exercised by the passing pixel test. The full
report records 35 passed, 3 skipped with explicit reasons, 1 existing dynamic
MetalFX interpolation partial, 152 declarations exercised, 14 partial, and
5,060 unverified. Window pixels and presented-time validation passed. The
report artifact is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-main-after-pr29-2026-12-17.json`.

## Metal 4 scissor-test verification — 2026-12-17

Extended the Metal 4 compiler/render/readback scenario with both a scissor
rectangle and the scissor-rectangle array API, using an in-bounds rectangle at
`(2, 0)` sized `1x4` on a `4x4` attachment. The viewport covers the right half,
while the scissor permits only its first column. Pixel readback confirms the
left half remains green from the first draw, column 2 is red from the scissored
draw, and column 3 stays at the black clear color. The test ran on Apple M6
with Metal API Validation enabled. The SDK declaration in
`MTL4RenderCommandEncoder.h` says the rectangle must lie completely within the
render attachment; this test uses an in-bounds rectangle and one array entry.

The candidate full hardware report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-scissor-candidate-2026-12-17.json`.
It records 35 passed, 3 skipped, and 1 partial scenario; 153 declarations
exercised, 14 partial, and 5,059 not verified. The main-thread window pixels
and presented-time checks passed. The report's source revision is the parent
commit, with hashes for the three candidate changes recorded in the JSON.

The one-element `setScissorRects` path was added and verified on the same M6
render target; readback still shows only column 2 red while column 3 remains
black. The candidate report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-scissor-array-candidate-2026-12-17.json`.
It records 35 passed, 3 skipped, and 1 partial scenario; 154 declarations
exercised, 14 partial, and 5,058 not verified. Both MTL4 scissor declarations
are marked exercised. This verifies a one-entry array at viewport index zero;
multiple viewport-index selection and the legacy encoder scissor methods remain
unverified.

## Metal 4 viewport/scissor array index selection — 2026-12-17

Extended the render test to emit `[[viewport_array_index]]` values 0 and 1
from separate vertex functions. It supplies two half-width viewports and two
scissor rectangles, with index 0 drawing green only in column 0 and index 1
red only in column 3. Readback confirms columns 1 and 2 remain at the black
clear color. This verifies that MTL4 selects both arrays using the vertex
shader's viewport index and that the safe slice APIs pass both entries to the
GPU. Metal API Validation was enabled on Apple M6.

The full candidate report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-viewport-scissor-index-candidate-2026-12-17.json`.
It records 35 passed, 3 skipped, and 1 partial; 153 declarations exercised,
14 partial, and 5,059 not verified. Window pixels and presented-time checks
passed. The test covers ordinary viewport index selection without vertex
amplification; vertex amplification mapping and legacy encoder viewport/scissor
methods remain unverified. In this current scenario the MTL4 single viewport
and single scissor setters are also not exercised.

## Metal 4 instanced primitive draw — 2026-12-17

Added a two-instance non-indexed draw. The vertex shader uses Metal's
`[[instance_id]]` to select both `[[viewport_array_index]]` and the output
color: instance 0 targets the left viewport/scissor in green, and instance 1
targets the right viewport/scissor in red. GPU readback confirms the distinct
columns, validating instance count, instance ID progression, and raster output
on Apple M6 with Metal API Validation enabled. The SDK header documents IDs from
zero through `instanceCount - 1` for this selector.

The full candidate report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-instanced-draw-candidate-2026-12-17.json`.
It records 35 passed, 3 skipped, and 1 partial; 154 declarations exercised,
14 partial, and 5,058 not verified. Window pixels and presented-time checks
passed. The base-instance overload, indexed instancing, and legacy instanced
draw remain unverified.

## Metal 4 primitive draw with base instance — 2026-12-17

Added a second instanced draw using `baseInstance = 4` and
`instanceCount = 2`. Its vertex shader receives instance IDs 4 and 5, maps them
to viewport indices 0 and 1, and emits green and red respectively. Readback
confirms the expected left/right columns. This validates the base-instance
selector's instance-ID offset on Apple M6 with Metal API Validation enabled.
The SDK header specifies the inclusive start and end relationship as
`baseInstance` through `baseInstance + instanceCount - 1`.

The full candidate report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-base-instance-candidate-2026-12-17.json`.
It records 35 passed, 3 skipped, and 1 partial; 155 declarations exercised,
14 partial, and 5,057 not verified. Window pixels and presented-time checks
passed. Indexed base-instance drawing and indirect argument base-instance
fields remain unverified.

## Metal 4 indexed instanced primitive draw — 2026-12-17

Added a two-instance indexed draw using the existing checked `UInt16` index
buffer and byte range. The vertex shader consumes instance IDs 0 and 1 to select
the paired viewport/scissor entries and green/red output. Pixel readback
matches the non-indexed instancing result, covering the indexed instanced
selector, index-buffer range, instance count, and raster output on Apple M6 with
Metal API Validation enabled.

The full candidate report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-indexed-instancing-candidate-2026-12-17.json`.
It records 35 passed, 3 skipped, and 1 partial; 156 declarations exercised,
14 partial, and 5,056 not verified. Window pixels and presented-time checks
passed. Indexed base-instance and indirect indexed draws remain unverified.

## Metal 4 non-indexed indirect primitive draw — 2026-12-17

Added an indirect render draw backed by a resident 16-byte argument buffer with
`vertexCount = 3`, `instanceCount = 2`, `vertexStart = 0`, and
`baseInstance = 0`. The shader uses the instance IDs to select the two
viewport/scissor entries; pixel readback matches the direct instanced draw.
This exercises argument-buffer address/range validation, residency, the MTL4
indirect selector, and rendered output on Apple M6 with Metal API Validation
enabled. The SDK declares the four consecutive `uint32_t` fields and requires
4-byte address alignment; the safe facade checks the 16-byte range and 4-byte
offset alignment.

The full candidate report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-indirect-draw-candidate-2026-12-17.json`.
It records 35 passed, 3 skipped, and 1 partial; 157 declarations exercised,
14 partial, and 5,055 not verified. Window pixels and presented-time checks
passed. The arguments in this scenario are CPU-written before GPU submission;
compute-produced indirect arguments and their synchronization remain
unverified. Indexed indirect draw and indirect-command-buffer execution also
remain unverified.

## Metal 4 compute-to-indirect-render synchronization — 2026-12-17

Extended the indirect draw scenario so a Metal 4 compute dispatch writes all
four indirect arguments (`vertexCount = 3`, `instanceCount = 2`,
`vertexStart = 0`, `baseInstance = 0`) into the resident argument buffer. The
compute encoder updates an `MTLFence` after `Dispatch`; the following render
encoder waits on that fence before `Vertex` work, then consumes the buffer via
the indirect draw. Pixel readback still confirms the expected green/red
instance output. This verifies compute-produced arguments and the same-queue
compute-to-render dependency, not only an indirect draw with CPU-seeded data.
Metal API Validation was enabled on Apple M6.

The full candidate report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-compute-indirect-final-2026-12-17.json`.
It records 35 passed, 3 skipped, and 1 partial; 158 declarations exercised,
14 partial, and 5,054 not verified. Window pixels and presented-time checks
passed. The API ledger maps the shared `MTL4CommandEncoder::waitForFence`
wrapper through its compute-encoder facade name, while this scenario invokes
that method on the render encoder. Cross-queue compute-to-render synchronization
and indirect indexed draws remain unverified.

## Metal 4 compute-produced indexed indirect draw — 2026-12-17

Extended the same compute-to-render scenario with a second compute dispatch
that writes the 20-byte indexed indirect argument block:
`indexCount = 3`, `instanceCount = 2`, `indexStart = 0`, `baseVertex = 0`,
and `baseInstance = 0`. The render encoder waits for the compute fence before
issuing `draw_indexed_primitives_indirect` against the checked UInt16 index
range. GPU readback confirms the expected instance colors. This verifies
compute-produced indexed arguments, index-buffer and argument-buffer
residency/ranges, same-queue synchronization, and final pixels on Apple M6
with Metal API Validation enabled.

The full candidate report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-indexed-indirect-candidate-2026-12-17.json`.
It records 35 passed, 3 skipped, and 1 partial; 159 declarations exercised,
14 partial, and 5,053 not verified. Window pixels and presented-time checks
passed. The legacy indexed indirect path, indexed indirect base-instance
variants, and cross-queue producer/consumer path remain unverified.

## Clean-main rerun after PR #39 — 2026-12-17

The suite was rerun from clean main at revision
`15bd7845af9d0948551f8d81761c86309789c72b` with Metal API Validation and the
main-thread window smoke enabled. The report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-main-after-pr39-2026-12-17.json`.
It records 35 passed, 3 explicitly skipped, and 1 partial scenario; 159
declarations exercised, 14 partial, and 5,053 not verified. The interpolation
diagnostic is unchanged. The Metal 4 window path passed with captured pixels
visible and a nonzero presented timestamp. The three skips remain the
unsupported capture destinations and two CAMetalLayer tests constrained to
libtest worker threads; equivalent layer and drawable paths passed in the
main-thread window process.

## Metal 4 cross-queue compute-to-render — 2026-12-17

Added a separate producer/consumer GPU test: queue A dispatches compute work to
write non-indexed indirect draw arguments, then signals an `MTLEvent`; queue B
waits for that event before consuming the arguments in an indirect render. The
rendered 4x4 target read back as green in all 16 pixels on Apple M6 with Metal
API Validation enabled. This directly exercises compute-to-render dependency
across two Metal 4 queues, beyond the existing compute-to-blit event test and
same-queue compute-to-render fence test.

The candidate hardware report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-cross-queue-render-2026-12-17.json`.
It records 36 passed, 3 explicitly skipped, and 1 partial scenario. The
interpolation partial is unchanged; window pixels and Metal 4 presented-time
checks passed. The report maps event signal/wait, queue residency, compute
dispatch/argument binding, and indirect render to this cross-queue scenario.

After PR #41 merged, the clean-main suite was rerun at revision
`39122f3c0063bd8df7557ad85c529010889bf9bf` on the same M6 host with Metal API
Validation and the main-thread window smoke enabled. Its report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-main-after-pr41-2026-12-17.json`.
It records 36 passed, 3 explicitly skipped, and 1 partial scenario; 159
declarations exercised, 14 partial, and 5,053 not verified. The cross-queue
compute-to-indirect-render readback passed again. The interpolation partial is
unchanged, and window pixels plus the Metal 4 presented-time check passed.

## Correction to PR #43's interpolation depth evidence — 2026-12-17

An audit found that PR #43's depth fixture patch matched earlier, similar code
instead of the dynamic moving-bar scenario. It changed the legacy temporal
scaler constant-image input and enabled reverse-Z in the static interpolator
test. The dynamic interpolation test still used a uniform `0.5` depth texture
and did not set `FrameInterpolatorBase::depthReversed`. Therefore the PR #43
report and the preceding “moving-depth input” summary do **not** demonstrate
the dynamic test with foreground/background depth. The reported 15 partial
declarations also assigned the frame-interpolator depth setter to that dynamic
scenario even though the setter ran in the static test.

The correction restores the unrelated constant-image fixture and moves the
foreground/background depth pattern and explicit reverse-Z configuration into
the moving-bar test. That test copies the actual R32Float texture back through a
Metal 4 command buffer and asserts foreground `1.0` and background `0.0` before
running the interpolator. A new full hardware report below records the corrected
fixture and its actual interpolation result.

On Apple M6/macOS 27.2.1 with Metal API Validation, the corrected candidate
report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-interpolation-depth-fixture-correction-2026-12-17.json`.
It records 36 passed, 3 explicitly skipped, and 1 partial scenario; 160
declarations exercised, 14 partial, and 5,052 not verified. GPU readback
confirms the intended reverse-Z values in the bound depth texture. The
interpolator still returns the current bar (`x=60..=99`, centroid `79.5`), so
dynamic interpolation remains unresolved. This report was generated from base
revision `e175f41b40ccbdcf2f66a3b8368ecdff68a13193` with the three listed working
tree changes.

## Clean-main rerun after PR #45 — 2026-12-17

After merging the interpolation depth-fixture correction, the hardware suite
was rerun from clean main at revision
`41bbc9ab65a3f0f5f9bed755a2b56163d04dca15` on Apple M6/macOS 27.2.1 with
Metal API Validation and the main-thread window smoke enabled. The report is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-main-after-pr45-2026-12-17.json`.
It records 36 passed, 3 explicitly skipped, and 1 partial scenario; 160
declarations exercised, 14 partial, and 5,052 not verified. The moving-depth
fixture and reverse-Z setting are now exercised by the dynamic interpolation
scenario, and GPU readback confirms foreground depth `1.0` and background
`0.0`. Interpolation remains partial: output still matches the current frame
(`x=60..=99`, centroid `79.5`). The main-thread window smoke confirms visible
screen pixels and the Metal 4 presented-time callback. Capture remains skipped
because neither runtime destination is supported in this process; two
CAMetalLayer unit tests remain skipped on libtest worker threads, with their
equivalent paths exercised by the main-thread smoke.

## Metal 4 GPU-generated indirect compute dispatch — 2026-12-17

A follow-up audit of the SDK contract found a bounds-check defect in
`RecordingComputeEncoder::dispatch_threads_indirect`: the FFI checked only 12
bytes, but `MTLDispatchThreadsIndirectArguments` contains both
`threadsPerGrid[3]` and `threadsPerThreadgroup[3]`, for 24 bytes total. The
checked range now requires all 24 bytes and preserves four-byte alignment.

The new M6 hardware scenario dispatches a producer kernel on one Metal 4 queue
to write the indirect argument block at byte offset 4, signals an `MTLEvent`,
and dispatches a consumer kernel on a second queue after waiting for that
value. GPU readback confirms exactly 13 output elements were written and the
remaining three sentinel values were untouched. A separate 12-byte buffer is
rejected as `InvalidArgument` before calling Metal. Metal API Validation was
enabled.

Candidate report:
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-gpu-generated-indirect-dispatch-candidate-2026-12-17.json`.
It records 37 passed, 3 explicitly skipped, and 1 partial scenario; 161
declarations exercised, 14 partial, and 5,051 not verified. The existing
interpolator partial remains unchanged. Window pixels and the Metal 4
presented-time check passed. This report was generated from base revision
`d1a10258aefa3cf8c5e101ce5caf2ed46e5175c5` with the three listed working tree
changes.

## Clean-main rerun after PR #48 — 2026-12-17

The hardware suite was rerun from clean main at revision
`52398144492987279af2ba02abae8d06a09ec5f9` on Apple M6/macOS 27.2.1 with
Metal API Validation and the main-thread window smoke enabled. The final report
is
`/Volumes/LexarSSD/Library/metal-rust-test-target/hardware-report-main-after-pr48-2026-12-17.json`.
It records an empty working tree and no changed-file hashes, 37 passed, 3
explicitly skipped, and 1 partial scenario; 161 declarations exercised, 14
partial, and 5,051 not verified. GPU-generated indirect compute dispatch and
its 24-byte range check pass again. The three skips retain explicit reasons:
GPU capture destinations are unavailable in this process, and two
CAMetalLayer tests require the main thread (their equivalent paths pass in the
window smoke). The moving-frame interpolator remains partial with current-frame
output only. Window pixels are visible and the Metal 4 presented-time callback
passes. The window smoke's generated build directory was removed after the run.
