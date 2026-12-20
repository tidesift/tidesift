//! OLTP row-oriented [`Record`] contract and optional [`Timestamped`] capability.

use crate::{
  codec::{ColumnReader, ColumnWriter, RecordSchema},
  id::Identifiable,
  name::TableName,
  time::Timestamp,
};

/// OLTP entity-row model persisted and updated by primary identifier.
///
/// Every `Record` requires [`Identifiable`] so row-oriented stores (PostgreSQL, SQLite, or
/// in-memory state tables) always have a strongly typed primary key for `get`, `insert`, `upsert`,
/// and `delete`. The same Rust struct may also implement [`Columnar`](crate::Columnar) for OLAP
/// batch ingestion without duplicating domain types.
///
/// No `Send`, `Sync`, `Debug`, or `'static` bounds are imposed by this trait.
pub trait Record: Identifiable + Sized {
  /// Durable table identifier for this record type.
  const TABLE: TableName;

  /// Returns the durable column schema for this record type.
  fn schema() -> RecordSchema;

  /// Encodes all fields of this record into `writer`.
  ///
  /// The caller (storage backend) owns calling [`ColumnWriter::finish`] to verify completeness.
  ///
  /// # Errors
  ///
  /// Returns `W::Error` if writing any column fails.
  fn write_columns<W: ColumnWriter>(&self, writer: &mut W) -> Result<(), W::Error>;

  /// Decodes a record instance from `reader`.
  ///
  /// The caller (storage backend) owns calling [`ColumnReader::finish`] to verify completeness.
  ///
  /// # Errors
  ///
  /// Returns `R::Error` if reading or validating any column fails.
  fn read_columns<R: ColumnReader>(reader: &mut R) -> Result<Self, R::Error>;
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
