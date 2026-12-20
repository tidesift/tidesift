//! OLTP row-oriented [`Record`] contract and optional [`Timestamped`] capability.

use crate::{id::Identifiable, name::TableName, time::Timestamp};

/// OLTP entity-row model persisted and updated by primary identifier.
///
/// Every `Record` requires [`Identifiable`] so row-oriented stores (PostgreSQL, SQLite, or
/// in-memory state tables) always have a strongly typed primary key for `get`, `insert`, `upsert`,
/// and `delete`. Schema selection, encoding, and decoding for a target storage dialect `D` are
/// provided through [`RowCodec<D>`](crate::RowCodec), allowing a single Rust struct to implement
/// both `Record` and [`Columnar`](crate::Columnar) while supporting dialect-specific
/// [`ColumnAs`](crate::ColumnAs) adapters.
///
/// No `Send`, `Sync`, `Debug`, or `'static` bounds are imposed by this trait.
pub trait Record: Identifiable + Sized {
  /// Durable table identifier for this record type.
  const TABLE: TableName;
}

/// Optional capability for entities that carry a canonical event timestamp.
///
/// Shared across OLTP [`Record`]s and OLAP [`Columnar`](crate::Columnar) models for time-based
/// partitioning, retention policies, and time-bucket aggregations.
pub trait Timestamped {
  /// Returns the canonical event timestamp for this entity.
  fn event_time(&self) -> Timestamp;
}

#[cfg(test)]
mod tests;
