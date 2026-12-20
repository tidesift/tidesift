//! OLAP column-oriented [`Columnar`] contract and Structure-of-Arrays [`ColumnBatch`] carrier.

use crate::{
  codec::{ColumnWriter, dialect},
  name::TableName,
};

/// OLAP columnar model for high-throughput batch writes and analytical scans.
///
/// Unlike [`Record`](crate::Record), `Columnar` intentionally does **not** require
/// [`Identifiable`](crate::Identifiable): append-only market observations such as raw trades, L2
/// book deltas, or funding snapshots need not have a unique primary key. A single Rust struct may
/// implement both [`Record`](crate::Record) and `Columnar` simultaneously, sharing its
/// dialect-aware [`RowCodec`](crate::RowCodec) implementation(s).
///
/// No `Identifiable`, `Send`, `Sync`, `Debug`, or `'static` bounds are imposed by this trait.
pub trait Columnar: Sized {
  /// Durable table or dataset identifier for this columnar model.
  const TABLE: TableName;
}

/// Structure-of-Arrays (SoA) batch carrier for a [`Columnar`] row type.
///
/// Implementations store each column contiguously—using growable vectors in heap-enabled
/// pipelines or pre-allocated fixed arrays in zero-allocation `#![no_std]` engines—without tying
/// [`Columnar`] types to a single batch representation or storage dialect.
pub trait ColumnBatch {
  /// Logical row type represented by this columnar batch.
  type Row: Columnar;

  /// Error returned when appending a row fails (for example, capacity exhaustion on a fixed
  /// pre-allocated batch).
  type Error;

  /// Returns the number of rows currently buffered in this batch.
  fn len(&self) -> usize;

  /// Returns `true` if this batch contains no rows.
  #[inline]
  fn is_empty(&self) -> bool {
    self.len() == 0
  }

  /// Appends a single row into the batch's column buffers.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if the row cannot be appended.
  fn push(&mut self, row: Self::Row) -> Result<(), Self::Error>;

  /// Appends all rows yielded by `rows`, stopping on the first error.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if appending any row fails.
  fn extend_rows<I>(&mut self, rows: I) -> Result<(), Self::Error>
  where
    I: IntoIterator<Item = Self::Row>,
  {
    for row in rows {
      self.push(row)?;
    }
    Ok(())
  }

  /// Removes all rows from the batch while retaining any pre-allocated column buffers.
  fn clear(&mut self);
}

/// Dialect-aware row encoder for a [`ColumnBatch`].
///
/// Parameterizing on `D: dialect::Dialect` lets a SoA batch encode columns with dialect-specific
/// [`ColumnAs`](crate::ColumnAs) adapters while keeping [`ColumnBatch`] itself dialect-agnostic.
pub trait ColumnBatchCodec<D: dialect::Dialect>: ColumnBatch {
  /// Encodes the row at `index` into `writer`.
  ///
  /// Returns `Ok(false)` when `index >= self.len()`, or `Ok(true)` after writing every column of
  /// that row. The caller owns calling [`ColumnWriter::finish`].
  ///
  /// # Errors
  ///
  /// Returns `W::Error` if writing any column fails.
  fn write_row<W>(&self, index: usize, writer: &mut W) -> Result<bool, W::Error>
  where
    W: ColumnWriter<Dialect = D>;
}

#[cfg(test)]
mod tests;
