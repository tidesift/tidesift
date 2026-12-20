# TideSift

Market-data archiving and universal exchange indexing workspace in Rust.

## Workspace Crates

| Crate | Scope | Feature Tiers |
| --- | --- | --- |
| `tidesift-core` | Shared zero-`tokio` wire contracts: 64-byte cache-line `FrameHeader`, `VenueId`, `StreamKind`, exchange lifecycle events (`EpochBoundary`, `GapMarker`, `BookResync`), 3-class `DedupKey`, canonical market records, and deterministic object-storage partition/manifest paths | `no_std` (default-free), `alloc`, `std`, optional `serde` |
| `tidesift` | Umbrella facade re-exporting `tidesift-core` (and future ergonomic indexing & archiver layers) | `no_std`, `alloc`, `std`, optional `serde` |

## Feature Tiers

- With no features enabled, `tidesift-core` and `tidesift` compile under `#![no_std]` with zero heap allocation.
- `alloc` enables heap-allocated record and manifest types without the standard library.
- `std` enables the standard library (default). `std` and `alloc` are independent tiers.
- `serde` enables `Serialize` and `Deserialize` implementations across core wire and record types.

## License

Licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT License ([LICENSE-MIT](LICENSE-MIT))

at your option.
