# Local compatibility patch

This directory mirrors `block` `0.1.6` from crates.io under its MIT license.
The original registry checksum is
`0d8c1fef690941d3e7788d328517591fecc684c084084702d6ff1641e993699a`.

The only source change replaces the uninhabited `enum Class {}` used for the
Objective-C block class token with an inhabited zero-length C struct. Rust's
`uninhabited_static` future-incompatibility lint rejects the original extern
static declaration. The token is only used through a pointer, so the FFI
layout and public API remain unchanged.

Remove this patch when the selected Metal / wgpu line stops depending on the
unfixed `block` crate or ships an equivalent upstream fix.
