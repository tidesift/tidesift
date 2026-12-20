# tidesift-core

Shared `#![no_std]`, zero-`tokio` wire contracts and canonical market-data models shared by
`tidesift` (archiver & ergonomic indexer) and `tideflow` (pre-allocated real-time engine).

## Contents

- **64-byte cache-line `FrameHeader`**: fixed little-endian binary header (`HEADER_LEN = 64`)
  combining payload length, frame kind, flags, venue/channel/instrument identifiers, feed sequence,
  exchange and receive timestamps, venue sequence, `xxh3_64` payload hash, and connection epoch.
- **Venue and stream registries**: compact `u16` wire identifiers for supported perpetual DEXes
  (plus reserved CEX IDs) and dataset streams.
- **Exchange lifecycle semantics**: `MarketOrder`, 3-class `DedupKey`, `EpochBoundary`,
  `GapMarker`, and `BookResync`.
- **Canonical dataset & manifest models** (enabled with `std` or `alloc`): Bronze raw-wire and
  Silver canonical record types, deterministic immutable R2/S3 partition path formatters, and
  hourly `_manifest-{HH}.json` audit metadata.
