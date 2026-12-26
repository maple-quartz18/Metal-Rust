# Native-object interoperability contract

This backend-only bridge allows an application already using objc2-metal to
retain the same Apple `MTLDevice` and `MTLTexture` objects in Metal-Rust. It
introduces neither a replacement allocation nor a copy of the imported image.
It uses a typed Objective-C borrow rather than a naked `c_void` pointer.

## Ownership and validation

- Use `metal_rust_ffi::Device::from_mtl_device_borrowed` with a live
  `&ProtocolObject<dyn MTLDevice>` supplied by Apple Metal.
- Use `metal_rust_ffi::Texture::from_mtl_texture_borrowed` with the imported
  device, a live `&ProtocolObject<dyn MTLTexture>`, and the required `TextureUsage`
  flags for the intended operation. Missing protocol metadata, nonconformance,
  mismatched native device identity, and missing explicitly requested usage bits
  return errors. `TextureUsage::UNKNOWN` means no explicit bits are requested;
  an unknown actual usage is conservatively rejected when nonzero bits are required.
- Each successful import uses `objc2::Message::retain()` to obtain its own
  retained reference. The external owner keeps its original reference. Normal
  `Retained` destruction releases exactly the reference owned by that wrapper;
  there is no raw ownership transfer or manual release to pair. Owned FFI
  wrappers move into the facade through the hidden `__private_from_ffi` bridge.
- The entry points are `unsafe` and `#[doc(hidden)]` at the backend boundary.
  Protocol conformance does not prove object liveness, genuine Metal provenance,
  resource backing or absence of concurrent GPU operations. Typed borrows ensure
  the argument cannot be null in sound Rust; they do not make a fabricated
  reference valid. The boundary does not accept arbitrary raw pointers.
- `ThreadBound` is unchanged: imported wrappers and facade wrappers are still
  `!Send + !Sync`. Do not use the bridge to move them across threads or to bypass
  the audited API's resource, residency, and synchronization contracts.

## Example: import from a native backend

A backend adapter depending on `metal-rust`, `metal-rust-ffi`, `objc2`, and
`objc2-metal` can use the following shape. The adapter's caller must establish
all safety preconditions before invoking this function; it is not a safe
constructor for arbitrary native resources.

```rust
use metal_rust::{Device, Texture, TextureUsage};
use metal_rust_ffi::{Device as FfiDevice, Error, Texture as FfiTexture};
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTLDevice, MTLTexture};

/// # Safety
/// The native objects are genuine, live Metal objects on the same device.
/// The adapter establishes exclusive synchronized access, stable backing,
/// valid usage and thread affinity for all use of the imported wrappers.
unsafe fn import_scene_texture(
    native_device: &ProtocolObject<dyn MTLDevice>,
    native_texture: &ProtocolObject<dyn MTLTexture>,
) -> Result<(Device, Texture), Error> {
    // SAFETY: inherited from the adapter's documented native-device contract.
    let ffi_device = unsafe { FfiDevice::from_mtl_device_borrowed(native_device) }?;
    // SAFETY: the native texture is live, initialized, synchronized and shares
    // the imported native device; required usage is checked before retain.
    let ffi_texture = unsafe {
        FfiTexture::from_mtl_texture_borrowed(
            &ffi_device,
            native_texture,
            TextureUsage::SHADER_READ,
        )
    }?;
    Ok((
        Device::__private_from_ffi(ffi_device),
        Texture::__private_from_ffi(ffi_texture),
    ))
}
```

The safe facade itself keeps `#![forbid(unsafe_code)]`, and its hidden bridge
consumes only already-owned FFI wrappers. The example requests shader-read usage
for a color input; for other resources select the actual usage requirements.

## GPU ownership handoff

A retained native reference is not a GPU fence. Import after producer completion,
then maintain correct access ordering whenever the external owner and Metal-Rust
reuse the texture. A CPU wait is a simple reference strategy for correctness
tests. Production GPU-only ordering may use an `MTLEvent`/`MTLSharedEvent`:
legacy command buffers signal after ending their producer encoder, and the Metal
4 queue waits for the corresponding value before submitting its consumer work.
Signal completion in the reverse direction before the producer reuses a texture.
Keep all resources and backing allocations valid until GPU completion, and use
residency sets as required. See Apple's
[MTLEvent documentation](https://developer.apple.com/documentation/metal/mtlevent).

Use the scaler's reported required color, motion, depth and output texture usage
flags rather than assuming a universal shader-write bit. Match the scaler's
actual pixel formats, dimensions, storage modes, content bounds and history
requirements. The import checks a requested usage mask only and cannot verify
that a scaler configuration or texture contents are valid. The application
must handle availability and errors for the selected Metal/MetalFX path.

## Validation

Run on a Mac with a compatible SDK and Metal device, with Metal API Validation:

```sh
MTL_DEBUG_LAYER=1 cargo test --workspace native_borrowed -- --nocapture
MTL_DEBUG_LAYER=1 cargo test --workspace backend_owned_ffi_wrappers -- --nocapture
cargo test --workspace --doc
python3 scripts/check-safety.py --send-sync-policy api/send-sync-policy.json
python3 -m unittest discover -s scripts/tests -q
```

The added native cases exercise an externally generated RGBA8 pattern, native
object identity, both owners' drop order, imported texture readback through an
independent legacy queue, a Metal 4 consumer when available, and rejection of
missing usage bits. A deterministic Rust test covers equal and distinct object
addresses and the different-device error. A real two-device import has not
been verified by this test. The producer uses completed GPU work
and a CPU wait before the independent consumer queue; this is not an
asynchronous shared-event production benchmark. The facade smoke separately
checks the owned FFI-to-facade bridge, and compile-fail and auto-trait assertions
protect the restricted entry points. Hardware execution must be reported
separately from source audits or cross-target compilation.
