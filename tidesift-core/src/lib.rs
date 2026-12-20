#![doc = include_str!("../README.md")]
#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(docsrs, allow(unused_attributes))]
#![deny(missing_docs)]

#[cfg(all(not(feature = "std"), not(test), feature = "alloc"))]
extern crate alloc as std;

#[cfg(all(not(feature = "std"), test))]
extern crate std;

/// Fixed 64-byte cache-line wire frame header, flags, frame kinds, and `xxh3_64` payload hashing.
pub mod frame;

/// Exchange lifecycle ordering, 3-class deduplication keys, gap markers, and epoch boundaries.
pub mod lifecycle;

/// UTC hour partitions, deterministic immutable R2/S3 path builders, and hourly audit manifests.
pub mod manifest;

/// Canonical Bronze raw-wire and Silver market-data record types.
pub mod records;

/// Compact wire identifiers for supported trading venues, streams, and storage layers.
pub mod venue;

pub use frame::{
  FrameFlags, FrameHeader, FrameHeaderError, FrameKind, HEADER_LEN, SCHEMA_VERSION_V1,
  payload_hash64,
};
pub use lifecycle::{BookResync, DedupKey, EpochBoundary, GapMarker, GapReason, MarketOrder};
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use manifest::{GapRecord, HourManifest, manifest_path, published_part_path, raw_part_path};
pub use manifest::{HourPartition, PartitionError};
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use records::{
  FundingOiRecord, InstrumentRecord, L2BookDeltaRecord, L2BookSnapshotRecord, LiquidationRecord,
  PriceLevel, RawWireRecord, TradeRecord,
};
pub use records::{RawWireKind, Side};
pub use venue::{
  ParseStorageLayerError, ParseStreamKindError, ParseVenueIdError, StorageLayer, StreamKind,
  VenueId,
};

#[cfg(test)]
mod tests;
