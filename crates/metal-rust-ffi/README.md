# metal-rust-ffi

Audited Objective-C interoperability boundary used by
[`metal-rust`](https://crates.io/crates/metal-rust).

This package exists separately so unsafe Objective-C message sends and
ownership assumptions have a crate-level boundary. It does not re-export raw
Objective-C bindings. Its ordinary Rust surface is safe; narrow hidden unsafe
native-object interop methods exist only for audited backend adapters. Typed
borrowed native devices and textures are retained independently. Applications
should depend on `metal-rust` rather than using this implementation crate
directly except at that explicit adapter boundary.

The source layout follows Apple's metal-cpp framework and header organization.
