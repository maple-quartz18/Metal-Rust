# Metal-Rust

**Native Metal and Metal 4 for Rust, with Apple's metal-cpp as the reference and a checked, safe Rust API.**

`metal-rust` is a low-overhead foundation for Apple GPU renderers, game engines,
graphics tools, and native backends. It keeps the Metal object model visible:
devices, resources, queues, command buffers, pipeline state, residency, and
presentation remain explicit. There is no cross-platform graphics API or
render-graph abstraction between the application and Metal.

The goal is the directness of Apple's [metal-cpp](https://developer.apple.com/metal/cpp/)
with Rust ownership, typed errors, and checked API boundaries. The public
facade uses `#![forbid(unsafe_code)]`; Objective-C messaging and reference
management are isolated in `metal-rust-ffi`. This is a native Apple-focused
binding, not an Apple product or an alternative GPU implementation.

## Why Metal-Rust?

| Approach | Best fit | Trade-off |
| --- | --- | --- |
| [metal-cpp](https://developer.apple.com/metal/cpp/) | Apple's official low-overhead C++ Metal interface | The application follows Cocoa lifetime rules, including Apple's `NS::SharedPtr` utilities where appropriate. |
| [objc2-metal](https://docs.rs/objc2-metal/latest/objc2_metal/) | Direct Rust bindings to Objective-C Metal, including Metal 4 APIs | The caller often has to uphold native API contracts around pointers, ranges, resource lifetimes, and synchronization. Metal-Rust uses this ecosystem internally rather than replacing it. |
| [wgpu](https://github.com/gfx-rs/wgpu) | Portable rendering and compute across multiple graphics backends | Its portable API intentionally abstracts backend-specific details; it is not a substitute for direct access to every native Metal feature. |
| **Metal-Rust** | Native Metal and Metal 4 applications written in Rust | Explicit Apple GPU control with an audited implementation boundary and Rust-oriented APIs; platform capabilities and synchronization still matter. |

Metal-Rust is designed to stay close to the cost model and vocabulary of
metal-cpp without requiring application code to handle Objective-C ownership
or manually send selectors. It adds validation and ownership checks where
needed, and does not claim benchmark-proven zero overhead or a performance
advantage over other bindings.

### Apple API coverage

The reference is a pinned metal-cpp SDK inventory, not an invented abstraction.
Every public declaration in that snapshot is tracked in
[`api/coverage.json`](api/coverage.json). The current
[coverage report](docs/API_COVERAGE.md) maps all **5,226 declarations**:

| Mapping | Declarations |
| --- | ---: |
| Implemented | 2,073 |
| Runtime availability-gated | 2,401 |
| Safe Rust substitutions | 752 |
| Unimplemented in the ledger | 0 |

Several C++ overloads can map to one checked Rust operation, and not every
mapped declaration has been independently exercised on hardware. Names and
ownership are idiomatic Rust, so the API is familiar to Metal developers but
is not a source-compatible C++ translation.

## What you can build

- **Native Metal:** buffers, textures, libraries, render and compute pipelines,
  command submission, capture, events, fences, heaps, and counters.
- **Metal 4:** command queues, command buffers and allocators, compiler and
  pipeline descriptors, argument tables, archives, residency, and counter heaps.
- **MetalFX:** runtime-gated legacy and Metal 4 spatial and temporal scaler
  descriptors, plus additional MetalFX interfaces tracked in the coverage ledger.
- **Presentation:** typed `CAMetalLayer` and drawable ownership, Metal 4 drawable
  wait/signal operations, and explicit presentation and completion.
- **Safe lifecycle:** owned RAII wrappers, checked ranges, typed error
  propagation, and recording/submission states instead of raw selectors.

## Getting started

Use Rust 1.87 or later and an Apple development environment with the appropriate
Metal SDK and runtime support. For this fork's current APIs, depend on the Git
repository and pin a tested revision in production:

```toml
[dependencies]
metal-rust = { git = "https://github.com/maple-quartz18/Metal-Rust" }
```

### Render and present with Metal 4

The following is the repository's standalone, main-thread
[drawable smoke example](examples/metal4_drawable_smoke.rs). It clears a drawable
using a Metal 4 render pass, submits the command buffer, and presents it without
raw Objective-C operations:

```rust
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
    queue.add_residency_set(&residency)?;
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
    println!("Metal 4 drawable render, signal, present and GPU completion succeeded");
    Ok(())
}
```

Run the example on a Metal 4-capable Mac:

```sh
MTL_DEBUG_LAYER=1 cargo run --example metal4_drawable_smoke
```

This is a minimal presentation smoke test, not a complete windowed renderer.
Applications still own their window, frame pacing, external resources, and
the relevant GPU synchronization.

## Incremental adoption and native-object interoperability

Metal-Rust is intended to fit into a native Metal renderer without requiring a
complete renderer rewrite. Its wrappers own the underlying native Metal objects,
so a carefully audited backend adapter can share the same allocations rather
than duplicate them merely to cross a library boundary.

The existing
[Metal-Rust / wgpu-hal 31 interop smoke](tools/hal-interop-smoke/README.md)
demonstrates the supported direction: Metal-Rust FFI objects are retained and
imported into `wgpu-hal` on the same native `MTLDevice`. The test uploads a known
4×4 RGBA8 pattern, hands the textures to a separate HAL queue, performs a GPU
copy, then reads the result back through Metal-Rust and compares every pixel.
The native-object handoff itself needs no new texture allocation or image copy;
the explicit GPU copy and CPU waits are part of the correctness test.

```text
Metal-Rust queue A → retained native MTLTexture → wgpu-hal queue B
                  completed producer work   →   fence completion
                           ← Metal-Rust readback and comparison
```

At the **FFI integration boundary only**, the test retains references like this
(excerpt from its [source](tools/hal-interop-smoke/src/main.rs)):

```rust
// SAFETY: the source and device are still owned, belong to the same native
// device, and the producer has completed before the HAL consumes the source.
let raw_device = unsafe { device.as_mtl_device() }.retain();
let raw_source_texture = unsafe { source.as_mtl_texture() }.retain();
```

The surrounding adapter owns the safety contract: device identity, reference
ownership, texture format and usage, hazard tracking, residency, queue
ordering, and GPU completion. The public `metal-rust` facade intentionally
does not provide raw texture or drawable access. Hidden device and texture bridges exist
for backend integration, but they are not general public raw-pointer APIs.
The native extraction calls remain unsafe in the FFI layer. The test-only HAL
dependency does not become a production dependency of either crate.

**Inbound interop:** audited backend adapters can import a live, typed borrowed
`MTLDevice` and `MTLTexture` through the hidden FFI methods
`Device::from_mtl_device_borrowed` and `Texture::from_mtl_texture_borrowed`.
Each successful import retains an independent reference to the same native
object; the texture import checks protocol conformance, native device identity,
and requested texture usage bits before retaining. Importing an already-owned
FFI wrapper into the safe facade uses `Device::__private_from_ffi` or
`Texture::__private_from_ffi` without exposing a native pointer there.
These are unsafe, narrowly audited FFI entry points for backend adapters, not a
safe arbitrary-pointer constructor. They do not synchronize queues or validate
all MetalFX binding requirements.

See [native interop contract and test commands](docs/NATIVE_INTEROP.md) for the
complete ownership, texture, and cross-queue requirements. The added hardware
scenarios are not claims of completed native execution or benchmark results.

## Runtime feature detection and fallback

Use capability checks and owned errors rather than assuming that a Metal 4
selector or MetalFX feature exists. The library exposes both legacy Metal
and Metal 4 APIs. Applications choose their own fallback, so a missing newer
feature need not force the entire application to stop.

For example, keep a legacy command-queue path and select Metal 4 when creation
succeeds. Fall back only for `Unsupported`; propagate other errors rather than
silently concealing them:

```rust
use metal_rust::{Device, Error, ErrorKind};

enum RenderQueue {
    Metal4(metal_rust::metal4::CommandQueue),
    Legacy(metal_rust::CommandQueue),
}

fn select_queue(device: &Device) -> Result<RenderQueue, Error> {
    match device.new_mtl4_command_queue() {
        Ok(queue) => Ok(RenderQueue::Metal4(queue)),
        Err(error) if error.kind() == ErrorKind::Unsupported => {
            device.new_command_queue(None).map(RenderQueue::Legacy)
        }
        Err(error) => Err(error),
    }
}
```

For spatial or temporal scaling, create a descriptor, check
`supports_metal4_fx(&device)` and `supports_device(&device)`, then configure the
matching scaler. Use `new_mtl4_scaler` with a Metal 4 compiler where supported,
`new_scaler` for the legacy MetalFX path, or an application-owned native-resolution
or alternative scaling path if both are unavailable. Capability checks and
successful creation are required; this does not establish a tested compatibility
matrix for all older macOS releases (including macOS 15).

See the executable [runtime-gating and MetalFX readback tests](tests/safe_api.rs)
for concrete configurations, residency, texture bindings, encoding, and readback.

## Hardware validation

The repository records real GPU results separately from API coverage. The
[hardware validation report](docs/HARDWARE_VALIDATION.md#clean-main-rerun-after-pr-48--2026-12-17)
documents a clean-main run on **Apple M6 / macOS 27.2.1**, at revision
[`5239814`](https://github.com/maple-quartz18/Metal-Rust/commit/52398144492987279af2ba02abae8d06a09ec5f9)
(2026-12-17), with Metal API Validation enabled:

- 37 scenarios passed, 3 explicitly skipped, 1 partial.
- Metal 4 rendering, compute, indirect dispatch and cross-queue synchronization
  were exercised with GPU readback; window pixels and presented-time checks passed.
- Legacy and Metal 4 spatial/temporal scaling have recorded GPU readback tests.
- Dynamic moving-frame interpolation remained partial: the output reproduced
  the current frame rather than demonstrating interpolated motion.

This is evidence for the exercised scenarios at the recorded revision, not
hardware verification of every mapped declaration or a game-engine benchmark.

## Using with egui

This project works together with
[`egui-mtl4`](https://github.com/maple-quartz18/egui-mtl4), an experimental
egui painter built on the Metal 4 APIs exposed here:

```text
egui application
      |
egui-mtl4::Painter
      |
metal-rust
      |
Metal 4 / CAMetalLayer
```

For a Metal 4 application with an egui overlay:

```toml
[dependencies]
egui = "0.36"
metal-rust = { git = "https://github.com/maple-quartz18/Metal-Rust" }
egui-mtl4 = { git = "https://github.com/maple-quartz18/egui-mtl4" }
```

Create one `metal_rust::Device`, one Metal 4 command queue, and one
`egui_mtl4::Painter` from that device. Register scene textures with the
painter when egui displays them, then pass the layer's residency set to
`Painter::render`. The painter owns UI translation, texture uploads, clipping,
frame slots, and Metal 4 UI drawing; the application still controls its window,
drawable lifecycle, presentation, and residency of external textures.

## Safety boundary

- The public `metal-rust` crate uses `#![forbid(unsafe_code)]`.
- Raw Objective-C messaging and ownership conversion are confined to the
  separately audited `metal-rust-ffi` crate. Explicit unsafe native-object
  extraction is confined to backend integration, not ordinary facade usage.
- Public facade APIs expose owned Rust values and typed RAII objects, not
  Objective-C pointers, selectors, `NSError **`, retain/release operations,
  or unchecked ranges.
- Owned native object wrappers are `!Send + !Sync` by default; thread safety
  requires a framework-backed audit.
- API contracts that cannot be represented safely remain unavailable or have
  checked Rust substitutes. The application must still respect GPU resource
  usage, synchronization, and shader correctness.

See [design](docs/DESIGN.md), [safety policy](docs/SAFETY.md),
[API coverage](docs/API_COVERAGE.md), and [hardware validation](docs/HARDWARE_VALIDATION.md).

## Development

```sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Use the tested fork revision in production applications until the corresponding
APIs are available from your chosen upstream.

## License

The project and `metal-rust-ffi` are licensed under Apache-2.0. The low-level
binding is independent of the GPL-3.0-only `egui-mtl4` painter.
