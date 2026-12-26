# Metal-Rust / `wgpu-hal` interop smoke test

This standalone macOS program verifies that Metal-Rust can hand retained native
objects to the exact `wgpu-hal` 31.0.1 Metal backend without adding a HAL
dependency to either production crate.

The default run creates two shared RGBA8 textures on one `MTLDevice`, uploads a
known 4×4 pattern through Metal-Rust queue A, waits for that producer work,
imports the device and textures into `wgpu-hal`, copies the source into the
destination on queue B, waits on the HAL fence, then reads the destination
through queue A and compares every pixel. It also checks that the wrappers and
facade types remain `!Send + !Sync`.

Run on macOS from the repository root:

```sh
MTL_DEBUG_LAYER=1 cargo run --manifest-path tools/hal-interop-smoke/Cargo.toml
```

The optional drawable check creates and presents one drawable on the process
main thread:

```sh
MTL_DEBUG_LAYER=1 METAL_RUST_TEST_DRAWABLE=1 cargo run --manifest-path tools/hal-interop-smoke/Cargo.toml
```

The CPU waits are deliberate: they establish an explicit cross-queue ownership
handoff for this correctness test. They are not a proposed production
synchronization strategy. A later asynchronous integration should use an
appropriate shared event and preserve the same resource lifetime and usage
invariants.

The crate is intentionally outside the main Cargo workspace. Its pinned HAL
dependencies and imports are test-only and do not become production
dependencies of `metal-rust` or `metal-rust-ffi`.
