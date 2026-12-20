//! Dialect-aware `M + N` column codec traits, schema descriptors, and zero-dependency dialect
//! markers.
//!
//! Domain types encode and decode once against [`ColumnWriter`] and [`ColumnReader`] (which carry
//! a consuming `finish(self)` completeness check), while storage backends implement those traits
//! once per engine. Optional [`ColumnAs`] adapters allow customizing how specific types (such as
//! exact fixed-point decimals) serialize under a particular [`dialect::Dialect`].

use core::fmt;

use crate::{
  name::{ColumnName, TableName},
  time::{Timestamp, civil},
};

/// Zero-dependency dialect marker types for backend-specific column encodings.
pub mod dialect {
  /// Marker trait implemented by zero-sized storage dialect tags.
  pub trait Dialect: Copy + 'static {
    /// Stable lowercase dialect identifier for diagnostics and metadata.
    const NAME: &'static str;
  }

  /// PostgreSQL storage dialect.
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  pub struct Postgres;

  impl Dialect for Postgres {
    const NAME: &'static str = "postgres";
  }

  /// DuckDB storage dialect.
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  pub struct DuckDb;

  impl Dialect for DuckDb {
    const NAME: &'static str = "duckdb";
  }

  /// ClickHouse storage dialect.
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  pub struct ClickHouse;

  impl Dialect for ClickHouse {
    const NAME: &'static str = "clickhouse";
  }

  /// Apache Parquet columnar file dialect.
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  pub struct Parquet;

  impl Dialect for Parquet {
    const NAME: &'static str = "parquet";
  }

  /// SQLite embedded database dialect.
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  pub struct Sqlite;

  impl Dialect for Sqlite {
    const NAME: &'static str = "sqlite";
  }

  /// In-memory storage dialect for tests and pre-allocated state tables.
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
  pub struct Memory;

  impl Dialect for Memory {
    const NAME: &'static str = "memory";
  }
}

/// Precision and scale parameters for a fixed-point decimal column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DecimalSpec {
  precision: u8,
  scale: i8,
}

impl DecimalSpec {
  /// Constructs a decimal specification in `const` contexts.
  ///
  /// # Panics
  ///
  /// Panics if `precision` is `0`.
  #[inline]
  pub const fn new(precision: u8, scale: i8) -> Self {
    if precision == 0 {
      panic!("decimal precision must be at least 1");
    }
    Self { precision, scale }
  }

  /// Fallibly constructs a decimal specification, returning `None` if `precision == 0`.
  #[inline]
  pub const fn try_new(precision: u8, scale: i8) -> Option<Self> {
    if precision == 0 {
      None
    } else {
      Some(Self { precision, scale })
    }
  }

  /// Returns the total number of significant decimal digits.
  #[inline]
  pub const fn precision(&self) -> u8 {
    self.precision
  }

  /// Returns the number of digits after the decimal point (may be negative for large powers of 10).
  #[inline]
  pub const fn scale(&self) -> i8 {
    self.scale
  }
}

/// Logical data type of a persisted column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ColumnType {
  /// Boolean (`bool`).
  Bool,
  /// Signed 8-bit integer (`i8`).
  I8,
  /// Signed 16-bit integer (`i16`).
  I16,
  /// Signed 32-bit integer (`i32`).
  I32,
  /// Signed 64-bit integer (`i64`).
  I64,
  /// Signed 128-bit integer (`i128`).
  I128,
  /// Unsigned 8-bit integer (`u8`).
  U8,
  /// Unsigned 16-bit integer (`u16`).
  U16,
  /// Unsigned 32-bit integer (`u32`).
  U32,
  /// Unsigned 64-bit integer (`u64`).
  U64,
  /// Unsigned 128-bit integer (`u128`).
  U128,
  /// 32-bit IEEE 754 floating-point number (`f32`).
  F32,
  /// 64-bit IEEE 754 floating-point number (`f64`).
  F64,
  /// UTF-8 encoded text string.
  Utf8,
  /// Variable-length binary byte sequence.
  Bytes,
  /// Fixed-width binary byte array of the enclosed length in bytes.
  FixedBytes(usize),
  /// Nanosecond-precision UTC instant (`jiff::Timestamp`).
  Timestamp,
  /// Proleptic Gregorian calendar date (`jiff::civil::Date`).
  Date,
  /// Civil date and wall-clock time without time zone (`jiff::civil::DateTime`).
  DateTime,
  /// Exact fixed-point decimal with explicit precision and scale.
  Decimal(DecimalSpec),
}

impl fmt::Display for ColumnType {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Bool => f.write_str("bool"),
      Self::I8 => f.write_str("i8"),
      Self::I16 => f.write_str("i16"),
      Self::I32 => f.write_str("i32"),
      Self::I64 => f.write_str("i64"),
      Self::I128 => f.write_str("i128"),
      Self::U8 => f.write_str("u8"),
      Self::U16 => f.write_str("u16"),
      Self::U32 => f.write_str("u32"),
      Self::U64 => f.write_str("u64"),
      Self::U128 => f.write_str("u128"),
      Self::F32 => f.write_str("f32"),
      Self::F64 => f.write_str("f64"),
      Self::Utf8 => f.write_str("utf8"),
      Self::Bytes => f.write_str("bytes"),
      Self::FixedBytes(len) => write!(f, "fixed_bytes({len})"),
      Self::Timestamp => f.write_str("timestamp"),
      Self::Date => f.write_str("date"),
      Self::DateTime => f.write_str("datetime"),
      Self::Decimal(spec) => write!(f, "decimal({}, {})", spec.precision, spec.scale),
    }
  }
}

/// Durable metadata describing a single column in a [`RecordSchema`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ColumnDef {
  name: ColumnName,
  column_type: ColumnType,
  nullable: bool,
}

impl ColumnDef {
  /// Creates a non-nullable column definition in `const` contexts.
  #[inline]
  pub const fn new(name: ColumnName, column_type: ColumnType) -> Self {
    Self {
      name,
      column_type,
      nullable: false,
    }
  }

  /// Sets whether the column permits `NULL` values.
  #[must_use]
  #[inline]
  pub const fn with_nullable(mut self, nullable: bool) -> Self {
    self.nullable = nullable;
    self
  }

  /// Returns the durable column identifier.
  #[inline]
  pub const fn name(&self) -> &ColumnName {
    &self.name
  }

  /// Returns the logical column data type.
  #[inline]
  pub const fn column_type(&self) -> ColumnType {
    self.column_type
  }

  /// Returns `true` if `NULL` values are allowed in this column.
  #[inline]
  pub const fn is_nullable(&self) -> bool {
    self.nullable
  }
}

/// Durable schema descriptor shared across OLTP `Record` and OLAP `Columnar` models.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecordSchema {
  table: TableName,
  columns: cower::Cow<'static, [ColumnDef]>,
}

impl RecordSchema {
  /// Creates a schema backed by a `'static` slice of column definitions in `const` contexts.
  #[inline]
  pub const fn new(table: TableName, columns: &'static [ColumnDef]) -> Self {
    Self {
      table,
      columns: cower::Cow::<[ColumnDef]>::from_static(columns),
    }
  }

  /// Creates a schema from an owned list of column definitions.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline]
  pub fn from_owned(table: TableName, columns: std::vec::Vec<ColumnDef>) -> Self {
    Self {
      table,
      columns: cower::Cow::<[ColumnDef]>::owned(columns),
    }
  }

  /// Returns the durable table or dataset identifier.
  #[inline]
  pub const fn table(&self) -> &TableName {
    &self.table
  }

  /// Returns all column definitions in declared schema order.
  #[inline]
  pub fn columns(&self) -> &[ColumnDef] {
    self.columns.as_ref()
  }

  /// Looks up a column definition by name.
  pub fn column(&self, name: &str) -> Option<&ColumnDef> {
    self.columns().iter().find(|col| col.name() == name)
  }
}

/// Typed, zero-allocation column encoder implemented by storage backends.
///
/// Backends finalize row encoding through [`Self::finish`], which consumes the writer and verifies
/// that all expected columns were written before producing [`Self::Output`].
pub trait ColumnWriter: Sized {
  /// Dialect marker identifying the target backend representation.
  type Dialect: dialect::Dialect;
  /// Finalized encoded row, frame, or write summary returned by [`Self::finish`].
  type Output;
  /// Error returned if a column write or completeness check fails.
  type Error;

  /// Constructs a backend error reporting an invalid or unrepresentable value for `name`.
  fn invalid_value(name: &ColumnName, reason: &'static str) -> Self::Error;

  /// Writes a `NULL` value for `name`.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if the column is non-nullable or encoding fails.
  fn write_null(&mut self, name: &ColumnName) -> Result<(), Self::Error>;

  /// Writes a boolean column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_bool(&mut self, name: &ColumnName, value: bool) -> Result<(), Self::Error>;

  /// Writes a signed 8-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_i8(&mut self, name: &ColumnName, value: i8) -> Result<(), Self::Error>;

  /// Writes a signed 16-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_i16(&mut self, name: &ColumnName, value: i16) -> Result<(), Self::Error>;

  /// Writes a signed 32-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_i32(&mut self, name: &ColumnName, value: i32) -> Result<(), Self::Error>;

  /// Writes a signed 64-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_i64(&mut self, name: &ColumnName, value: i64) -> Result<(), Self::Error>;

  /// Writes a signed 128-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_i128(&mut self, name: &ColumnName, value: i128) -> Result<(), Self::Error>;

  /// Writes an unsigned 8-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_u8(&mut self, name: &ColumnName, value: u8) -> Result<(), Self::Error>;

  /// Writes an unsigned 16-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_u16(&mut self, name: &ColumnName, value: u16) -> Result<(), Self::Error>;

  /// Writes an unsigned 32-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_u32(&mut self, name: &ColumnName, value: u32) -> Result<(), Self::Error>;

  /// Writes an unsigned 64-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_u64(&mut self, name: &ColumnName, value: u64) -> Result<(), Self::Error>;

  /// Writes an unsigned 128-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_u128(&mut self, name: &ColumnName, value: u128) -> Result<(), Self::Error>;

  /// Writes a 32-bit floating-point column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_f32(&mut self, name: &ColumnName, value: f32) -> Result<(), Self::Error>;

  /// Writes a 64-bit floating-point column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_f64(&mut self, name: &ColumnName, value: f64) -> Result<(), Self::Error>;

  /// Writes a UTF-8 string column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_str(&mut self, name: &ColumnName, value: &str) -> Result<(), Self::Error>;

  /// Writes a variable- or fixed-length byte slice column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_bytes(&mut self, name: &ColumnName, value: &[u8]) -> Result<(), Self::Error>;

  /// Writes a nanosecond-precision UTC [`Timestamp`] column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_timestamp(&mut self, name: &ColumnName, value: Timestamp) -> Result<(), Self::Error>;

  /// Writes a calendar [`civil::Date`] column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_date(&mut self, name: &ColumnName, value: civil::Date) -> Result<(), Self::Error>;

  /// Writes a civil [`civil::DateTime`] column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the column type mismatches.
  fn write_datetime(
    &mut self,
    name: &ColumnName,
    value: civil::DateTime,
  ) -> Result<(), Self::Error>;

  /// Writes an exact fixed-point decimal as `(mantissa, spec)` where the numeric value equals
  /// `mantissa * 10^(-spec.scale())`.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if writing fails or the value exceeds the column precision.
  fn write_decimal(
    &mut self,
    name: &ColumnName,
    mantissa: i128,
    spec: DecimalSpec,
  ) -> Result<(), Self::Error>;

  /// Finalizes writing and verifies that all expected columns were populated.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if required columns are missing or finalization fails.
  fn finish(self) -> Result<Self::Output, Self::Error>;
}

/// Typed, zero-allocation column decoder implemented by storage backends.
///
/// Backends finalize row decoding through [`Self::finish`], which consumes the reader and verifies
/// that every expected column was consumed cleanly.
pub trait ColumnReader: Sized {
  /// Dialect marker identifying the source backend representation.
  type Dialect: dialect::Dialect;
  /// Error returned if reading, type conversion, or completeness verification fails.
  type Error;

  /// Constructs a backend error reporting an invalid or incompatible decoded value for `name`.
  fn invalid_value(name: &ColumnName, reason: &'static str) -> Self::Error;

  /// Inspects whether `name` is `NULL`.
  ///
  /// When this method returns `Ok(true)`, the null slot is consumed and the caller must not invoke
  /// a typed `read_*` method for `name`. When it returns `Ok(false)`, the caller must follow with
  /// the appropriate typed `read_*` call for `name`.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if the column is missing or reading the null marker fails.
  fn read_is_null(&mut self, name: &ColumnName) -> Result<bool, Self::Error>;

  /// Reads a boolean column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if the column is null, missing, or has an incompatible type.
  fn read_bool(&mut self, name: &ColumnName) -> Result<bool, Self::Error>;

  /// Reads a signed 8-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_i8(&mut self, name: &ColumnName) -> Result<i8, Self::Error>;

  /// Reads a signed 16-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_i16(&mut self, name: &ColumnName) -> Result<i16, Self::Error>;

  /// Reads a signed 32-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_i32(&mut self, name: &ColumnName) -> Result<i32, Self::Error>;

  /// Reads a signed 64-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_i64(&mut self, name: &ColumnName) -> Result<i64, Self::Error>;

  /// Reads a signed 128-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_i128(&mut self, name: &ColumnName) -> Result<i128, Self::Error>;

  /// Reads an unsigned 8-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_u8(&mut self, name: &ColumnName) -> Result<u8, Self::Error>;

  /// Reads an unsigned 16-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_u16(&mut self, name: &ColumnName) -> Result<u16, Self::Error>;

  /// Reads an unsigned 32-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_u32(&mut self, name: &ColumnName) -> Result<u32, Self::Error>;

  /// Reads an unsigned 64-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_u64(&mut self, name: &ColumnName) -> Result<u64, Self::Error>;

  /// Reads an unsigned 128-bit integer column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_u128(&mut self, name: &ColumnName) -> Result<u128, Self::Error>;

  /// Reads a 32-bit floating-point column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_f32(&mut self, name: &ColumnName) -> Result<f32, Self::Error>;

  /// Reads a 64-bit floating-point column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_f64(&mut self, name: &ColumnName) -> Result<f64, Self::Error>;

  /// Reads a UTF-8 string column by passing the borrowed slice to `visit` without requiring heap
  /// allocation.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails, UTF-8 decoding fails, or `visit` returns an error.
  fn read_str<T, F>(&mut self, name: &ColumnName, visit: F) -> Result<T, Self::Error>
  where
    F: FnOnce(&str) -> Result<T, Self::Error>;

  /// Reads a byte slice column by passing the borrowed bytes to `visit` without requiring heap
  /// allocation.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or `visit` returns an error.
  fn read_bytes<T, F>(&mut self, name: &ColumnName, visit: F) -> Result<T, Self::Error>
  where
    F: FnOnce(&[u8]) -> Result<T, Self::Error>;

  /// Reads a nanosecond-precision UTC [`Timestamp`] column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_timestamp(&mut self, name: &ColumnName) -> Result<Timestamp, Self::Error>;

  /// Reads a calendar [`civil::Date`] column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_date(&mut self, name: &ColumnName) -> Result<civil::Date, Self::Error>;

  /// Reads a civil [`civil::DateTime`] column value.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column type mismatches.
  fn read_datetime(&mut self, name: &ColumnName) -> Result<civil::DateTime, Self::Error>;

  /// Reads an exact fixed-point decimal mantissa scaled according to `spec`.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the stored decimal is incompatible with `spec`.
  fn read_decimal(&mut self, name: &ColumnName, spec: DecimalSpec) -> Result<i128, Self::Error>;

  /// Helper that checks [`Self::read_is_null`] and invokes `read_value` only when non-null.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if checking nullness or reading the inner value fails.
  #[inline]
  fn read_nullable<T, F>(
    &mut self,
    name: &ColumnName,
    read_value: F,
  ) -> Result<Option<T>, Self::Error>
  where
    F: FnOnce(&mut Self, &ColumnName) -> Result<T, Self::Error>,
  {
    if self.read_is_null(name)? {
      Ok(None)
    } else {
      read_value(self, name).map(Some)
    }
  }

  /// Reads a UTF-8 column into an owned `String`.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column is null/incompatible.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline]
  fn read_string(&mut self, name: &ColumnName) -> Result<std::string::String, Self::Error> {
    self.read_str(name, |s| Ok(std::string::String::from(s)))
  }

  /// Reads a binary column into an owned `Vec<u8>`.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading fails or the column is null/incompatible.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline]
  fn read_byte_vec(&mut self, name: &ColumnName) -> Result<std::vec::Vec<u8>, Self::Error> {
    self.read_bytes(name, |bytes| Ok(std::vec::Vec::from(bytes)))
  }

  /// Finalizes reading and verifies that all expected columns were consumed.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if trailing unread columns remain or verification fails.
  fn finish(self) -> Result<(), Self::Error>;
}

/// Optional dialect-specific column encoding and decoding adapter for a value of type `T`.
///
/// Implementing `ColumnAs<T, D>` on a local zero-sized adapter marker lets downstream crates
/// customize how foreign types (such as arbitrary-precision fixed-point numbers or identifiers)
/// persist in each [`dialect::Dialect`] without violating Rust's orphan rules.
pub trait ColumnAs<T, D: dialect::Dialect> {
  /// Logical [`ColumnType`] produced by this adapter under dialect `D`.
  const COLUMN_TYPE: ColumnType;

  /// Encodes `value` into `writer` under column `name`.
  ///
  /// # Errors
  ///
  /// Returns `W::Error` if encoding fails.
  fn write_column<W>(value: &T, name: &ColumnName, writer: &mut W) -> Result<(), W::Error>
  where
    W: ColumnWriter<Dialect = D>;

  /// Decodes a value of type `T` from `reader` under column `name`.
  ///
  /// # Errors
  ///
  /// Returns `R::Error` if reading or conversion fails.
  fn read_column<R>(name: &ColumnName, reader: &mut R) -> Result<T, R::Error>
  where
    R: ColumnReader<Dialect = D>;
}

/// Marker trait certifying that `Self` implements [`ColumnAs<T, D>`](ColumnAs) for a strictly
/// non-null payload of type `T` under dialect `D`.
///
/// Parameterizing on `(T, D)` binds the non-null guarantee to one exact [`ColumnAs`]
/// implementation, so a downstream dialect implementing `ColumnAs<Option<T>, MyDialect>` for
/// [`Same`] cannot accidentally unlock `ColumnAs<Option<Option<T>>, MyDialect>` for `Option<Same>`.
///
/// Only adapters implementing `NonNullColumnAs<T, D>` may be lifted into `Option<A>` to encode and
/// decode `Option<T>`. Because `Option<A>` intentionally does **not** implement
/// `NonNullColumnAs`, nested nullable adapters fail to compile instead of silently collapsing
/// `None` and `Some(None)` into one `NULL` or probing [`ColumnReader::read_is_null`] twice:
///
/// ```compile_fail,E0277
/// use tidesift_proto::{ColumnAs, ColumnType, Same, dialect};
///
/// const _: ColumnType =
///   <Option<Option<Same>> as ColumnAs<Option<Option<u64>>, dialect::Memory>>::COLUMN_TYPE;
/// ```
///
/// A custom dialect implementing `ColumnAs<Option<u64>, MyDialect>` for [`Same`] likewise cannot
/// lift into `Option<Same>` for `Option<Option<u64>>`:
///
/// ```compile_fail,E0277
/// use tidesift_proto::{
///   ColumnAs, ColumnName, ColumnReader, ColumnType, ColumnWriter, Same, dialect,
/// };
///
/// #[derive(Clone, Copy)]
/// struct CustomDialect;
///
/// impl dialect::Dialect for CustomDialect {
///   const NAME: &'static str = "custom";
/// }
///
/// impl ColumnAs<Option<u64>, CustomDialect> for Same {
///   const COLUMN_TYPE: ColumnType = ColumnType::U64;
///
///   fn write_column<W>(value: &Option<u64>, name: &ColumnName, writer: &mut W) -> Result<(), W::Error>
///   where
///     W: ColumnWriter<Dialect = CustomDialect>,
///   {
///     <Option<Same> as ColumnAs<Option<u64>, CustomDialect>>::write_column(value, name, writer)
///   }
///
///   fn read_column<R>(name: &ColumnName, reader: &mut R) -> Result<Option<u64>, R::Error>
///   where
///     R: ColumnReader<Dialect = CustomDialect>,
///   {
///     <Option<Same> as ColumnAs<Option<u64>, CustomDialect>>::read_column(name, reader)
///   }
/// }
///
/// const _: ColumnType =
///   <Option<Same> as ColumnAs<Option<Option<u64>>, CustomDialect>>::COLUMN_TYPE;
/// ```
///
/// Implementations must never call [`ColumnWriter::write_null`] or
/// [`ColumnReader::read_is_null`].
pub trait NonNullColumnAs<T, D: dialect::Dialect>: ColumnAs<T, D> {}

/// Dialect-specific schema, encoding, and decoding contract for a row type.
///
/// Parameterizing on `D: dialect::Dialect` allows a domain model to implement `RowCodec<D>` once
/// generically for all dialects when using universal column primitives, or selectively for the
/// dialects supported by its [`ColumnAs`] adapters, with a dialect-appropriate [`RecordSchema`].
pub trait RowCodec<D: dialect::Dialect>: Sized {
  /// Returns the durable column schema for this row type under dialect `D`.
  ///
  /// For types implementing [`Record`](crate::Record) or [`Columnar`](crate::Columnar), the
  /// returned schema's table should match `TABLE`.
  fn schema() -> RecordSchema;

  /// Encodes all fields of this row into `writer`.
  ///
  /// The caller (storage backend) owns calling [`ColumnWriter::finish`] to verify completeness.
  ///
  /// # Errors
  ///
  /// Returns `W::Error` if writing any column fails.
  fn write_columns<W>(&self, writer: &mut W) -> Result<(), W::Error>
  where
    W: ColumnWriter<Dialect = D>;

  /// Decodes a row instance from `reader`.
  ///
  /// The caller (storage backend) owns calling [`ColumnReader::finish`] to verify completeness.
  ///
  /// # Errors
  ///
  /// Returns `R::Error` if reading or validating any column fails.
  fn read_columns<R>(reader: &mut R) -> Result<Self, R::Error>
  where
    R: ColumnReader<Dialect = D>;
}

/// Identity [`ColumnAs`] adapter forwarding scalar primitives, timestamps, dates, fixed byte
/// arrays, and (under `alloc` or `std`) `String`/`Vec<u8>` directly to [`ColumnWriter`] and
/// [`ColumnReader`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Same;

macro_rules! impl_same_scalar {
  ($ty:ty, $col_ty:expr, $write_fn:ident, $read_fn:ident) => {
    impl<D: dialect::Dialect> ColumnAs<$ty, D> for Same {
      const COLUMN_TYPE: ColumnType = $col_ty;

      #[inline]
      fn write_column<W>(value: &$ty, name: &ColumnName, writer: &mut W) -> Result<(), W::Error>
      where
        W: ColumnWriter<Dialect = D>,
      {
        writer.$write_fn(name, *value)
      }

      #[inline]
      fn read_column<R>(name: &ColumnName, reader: &mut R) -> Result<$ty, R::Error>
      where
        R: ColumnReader<Dialect = D>,
      {
        reader.$read_fn(name)
      }
    }

    impl<D: dialect::Dialect> NonNullColumnAs<$ty, D> for Same {}
  };
}

impl_same_scalar!(bool, ColumnType::Bool, write_bool, read_bool);
impl_same_scalar!(i8, ColumnType::I8, write_i8, read_i8);
impl_same_scalar!(i16, ColumnType::I16, write_i16, read_i16);
impl_same_scalar!(i32, ColumnType::I32, write_i32, read_i32);
impl_same_scalar!(i64, ColumnType::I64, write_i64, read_i64);
impl_same_scalar!(i128, ColumnType::I128, write_i128, read_i128);
impl_same_scalar!(u8, ColumnType::U8, write_u8, read_u8);
impl_same_scalar!(u16, ColumnType::U16, write_u16, read_u16);
impl_same_scalar!(u32, ColumnType::U32, write_u32, read_u32);
impl_same_scalar!(u64, ColumnType::U64, write_u64, read_u64);
impl_same_scalar!(u128, ColumnType::U128, write_u128, read_u128);
impl_same_scalar!(f32, ColumnType::F32, write_f32, read_f32);
impl_same_scalar!(f64, ColumnType::F64, write_f64, read_f64);
impl_same_scalar!(
  Timestamp,
  ColumnType::Timestamp,
  write_timestamp,
  read_timestamp
);
impl_same_scalar!(civil::Date, ColumnType::Date, write_date, read_date);
impl_same_scalar!(
  civil::DateTime,
  ColumnType::DateTime,
  write_datetime,
  read_datetime
);

impl<const N: usize, D: dialect::Dialect> ColumnAs<[u8; N], D> for Same {
  const COLUMN_TYPE: ColumnType = ColumnType::FixedBytes(N);

  #[inline]
  fn write_column<W>(value: &[u8; N], name: &ColumnName, writer: &mut W) -> Result<(), W::Error>
  where
    W: ColumnWriter<Dialect = D>,
  {
    writer.write_bytes(name, value.as_slice())
  }

  #[inline]
  fn read_column<R>(name: &ColumnName, reader: &mut R) -> Result<[u8; N], R::Error>
  where
    R: ColumnReader<Dialect = D>,
  {
    reader.read_bytes(name, |bytes| {
      bytes
        .try_into()
        .map_err(|_| R::invalid_value(name, "fixed-byte column length mismatch"))
    })
  }
}

impl<const N: usize, D: dialect::Dialect> NonNullColumnAs<[u8; N], D> for Same {}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D: dialect::Dialect> ColumnAs<std::string::String, D> for Same {
  const COLUMN_TYPE: ColumnType = ColumnType::Utf8;

  #[inline]
  fn write_column<W>(
    value: &std::string::String,
    name: &ColumnName,
    writer: &mut W,
  ) -> Result<(), W::Error>
  where
    W: ColumnWriter<Dialect = D>,
  {
    writer.write_str(name, value.as_str())
  }

  #[inline]
  fn read_column<R>(name: &ColumnName, reader: &mut R) -> Result<std::string::String, R::Error>
  where
    R: ColumnReader<Dialect = D>,
  {
    reader.read_string(name)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D: dialect::Dialect> NonNullColumnAs<std::string::String, D> for Same {}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D: dialect::Dialect> ColumnAs<std::vec::Vec<u8>, D> for Same {
  const COLUMN_TYPE: ColumnType = ColumnType::Bytes;

  #[inline]
  fn write_column<W>(
    value: &std::vec::Vec<u8>,
    name: &ColumnName,
    writer: &mut W,
  ) -> Result<(), W::Error>
  where
    W: ColumnWriter<Dialect = D>,
  {
    writer.write_bytes(name, value.as_slice())
  }

  #[inline]
  fn read_column<R>(name: &ColumnName, reader: &mut R) -> Result<std::vec::Vec<u8>, R::Error>
  where
    R: ColumnReader<Dialect = D>,
  {
    reader.read_byte_vec(name)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D: dialect::Dialect> NonNullColumnAs<std::vec::Vec<u8>, D> for Same {}

impl<A, T, D> ColumnAs<Option<T>, D> for Option<A>
where
  A: NonNullColumnAs<T, D>,
  D: dialect::Dialect,
{
  const COLUMN_TYPE: ColumnType = A::COLUMN_TYPE;

  #[inline]
  fn write_column<W>(value: &Option<T>, name: &ColumnName, writer: &mut W) -> Result<(), W::Error>
  where
    W: ColumnWriter<Dialect = D>,
  {
    match value {
      Some(inner) => A::write_column(inner, name, writer),
      None => writer.write_null(name),
    }
  }

  #[inline]
  fn read_column<R>(name: &ColumnName, reader: &mut R) -> Result<Option<T>, R::Error>
  where
    R: ColumnReader<Dialect = D>,
  {
    if reader.read_is_null(name)? {
      Ok(None)
    } else {
      A::read_column(name, reader).map(Some)
    }
  }
}

#[cfg(feature = "serde")]
mod serde_impls {
  use core::fmt;

  use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, EnumAccess, IgnoredAny, MapAccess, SeqAccess, VariantAccess, Visitor},
    ser::SerializeStruct,
  };

  use super::{ColumnDef, ColumnType, DecimalSpec, RecordSchema};

  const DECIMAL_FIELDS: &[&str] = &["precision", "scale"];

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl Serialize for DecimalSpec {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      let mut state = serializer.serialize_struct("DecimalSpec", DECIMAL_FIELDS.len())?;
      state.serialize_field("precision", &self.precision)?;
      state.serialize_field("scale", &self.scale)?;
      state.end()
    }
  }

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl<'de> Deserialize<'de> for DecimalSpec {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      enum Field {
        Precision,
        Scale,
        Ignore,
      }

      impl<'de> Deserialize<'de> for Field {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
          struct FieldVisitor;

          impl Visitor<'_> for FieldVisitor {
            type Value = Field;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
              formatter.write_str("`precision` or `scale`")
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
              match value {
                0 => Ok(Field::Precision),
                1 => Ok(Field::Scale),
                _ => Ok(Field::Ignore),
              }
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
              match value {
                "precision" => Ok(Field::Precision),
                "scale" => Ok(Field::Scale),
                _ => Ok(Field::Ignore),
              }
            }

            fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
              match value {
                b"precision" => Ok(Field::Precision),
                b"scale" => Ok(Field::Scale),
                _ => Ok(Field::Ignore),
              }
            }
          }

          deserializer.deserialize_identifier(FieldVisitor)
        }
      }

      struct SpecVisitor;

      impl<'de> Visitor<'de> for SpecVisitor {
        type Value = DecimalSpec;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
          formatter.write_str("struct DecimalSpec")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
          let precision: u8 = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(0, &self))?;
          let scale: i8 = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(1, &self))?;
          DecimalSpec::try_new(precision, scale)
            .ok_or_else(|| de::Error::custom("decimal precision must be at least 1"))
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
          let mut precision: Option<u8> = None;
          let mut scale: Option<i8> = None;

          while let Some(key) = map.next_key::<Field>()? {
            match key {
              Field::Precision => {
                if precision.is_some() {
                  return Err(de::Error::duplicate_field("precision"));
                }
                precision = Some(map.next_value()?);
              }
              Field::Scale => {
                if scale.is_some() {
                  return Err(de::Error::duplicate_field("scale"));
                }
                scale = Some(map.next_value()?);
              }
              Field::Ignore => {
                let _ = map.next_value::<IgnoredAny>()?;
              }
            }
          }

          let precision = precision.ok_or_else(|| de::Error::missing_field("precision"))?;
          let scale = scale.ok_or_else(|| de::Error::missing_field("scale"))?;
          DecimalSpec::try_new(precision, scale)
            .ok_or_else(|| de::Error::custom("decimal precision must be at least 1"))
        }
      }

      deserializer.deserialize_struct("DecimalSpec", DECIMAL_FIELDS, SpecVisitor)
    }
  }

  const COLUMN_TYPE_VARIANTS: &[&str] = &[
    "Bool",
    "I8",
    "I16",
    "I32",
    "I64",
    "I128",
    "U8",
    "U16",
    "U32",
    "U64",
    "U128",
    "F32",
    "F64",
    "Utf8",
    "Bytes",
    "FixedBytes",
    "Timestamp",
    "Date",
    "DateTime",
    "Decimal",
  ];

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl Serialize for ColumnType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      match self {
        Self::Bool => serializer.serialize_unit_variant("ColumnType", 0, "Bool"),
        Self::I8 => serializer.serialize_unit_variant("ColumnType", 1, "I8"),
        Self::I16 => serializer.serialize_unit_variant("ColumnType", 2, "I16"),
        Self::I32 => serializer.serialize_unit_variant("ColumnType", 3, "I32"),
        Self::I64 => serializer.serialize_unit_variant("ColumnType", 4, "I64"),
        Self::I128 => serializer.serialize_unit_variant("ColumnType", 5, "I128"),
        Self::U8 => serializer.serialize_unit_variant("ColumnType", 6, "U8"),
        Self::U16 => serializer.serialize_unit_variant("ColumnType", 7, "U16"),
        Self::U32 => serializer.serialize_unit_variant("ColumnType", 8, "U32"),
        Self::U64 => serializer.serialize_unit_variant("ColumnType", 9, "U64"),
        Self::U128 => serializer.serialize_unit_variant("ColumnType", 10, "U128"),
        Self::F32 => serializer.serialize_unit_variant("ColumnType", 11, "F32"),
        Self::F64 => serializer.serialize_unit_variant("ColumnType", 12, "F64"),
        Self::Utf8 => serializer.serialize_unit_variant("ColumnType", 13, "Utf8"),
        Self::Bytes => serializer.serialize_unit_variant("ColumnType", 14, "Bytes"),
        Self::FixedBytes(len) => {
          serializer.serialize_newtype_variant("ColumnType", 15, "FixedBytes", len)
        }
        Self::Timestamp => serializer.serialize_unit_variant("ColumnType", 16, "Timestamp"),
        Self::Date => serializer.serialize_unit_variant("ColumnType", 17, "Date"),
        Self::DateTime => serializer.serialize_unit_variant("ColumnType", 18, "DateTime"),
        Self::Decimal(spec) => {
          serializer.serialize_newtype_variant("ColumnType", 19, "Decimal", spec)
        }
      }
    }
  }

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl<'de> Deserialize<'de> for ColumnType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      enum Variant {
        Bool,
        I8,
        I16,
        I32,
        I64,
        I128,
        U8,
        U16,
        U32,
        U64,
        U128,
        F32,
        F64,
        Utf8,
        Bytes,
        FixedBytes,
        Timestamp,
        Date,
        DateTime,
        Decimal,
      }

      impl<'de> Deserialize<'de> for Variant {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
          struct VariantVisitor;

          impl Visitor<'_> for VariantVisitor {
            type Value = Variant;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
              formatter.write_str("variant identifier for ColumnType")
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
              match value {
                0 => Ok(Variant::Bool),
                1 => Ok(Variant::I8),
                2 => Ok(Variant::I16),
                3 => Ok(Variant::I32),
                4 => Ok(Variant::I64),
                5 => Ok(Variant::I128),
                6 => Ok(Variant::U8),
                7 => Ok(Variant::U16),
                8 => Ok(Variant::U32),
                9 => Ok(Variant::U64),
                10 => Ok(Variant::U128),
                11 => Ok(Variant::F32),
                12 => Ok(Variant::F64),
                13 => Ok(Variant::Utf8),
                14 => Ok(Variant::Bytes),
                15 => Ok(Variant::FixedBytes),
                16 => Ok(Variant::Timestamp),
                17 => Ok(Variant::Date),
                18 => Ok(Variant::DateTime),
                19 => Ok(Variant::Decimal),
                other => Err(E::invalid_value(
                  de::Unexpected::Unsigned(other),
                  &"variant index 0 <= i < 20",
                )),
              }
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
              match value {
                "Bool" => Ok(Variant::Bool),
                "I8" => Ok(Variant::I8),
                "I16" => Ok(Variant::I16),
                "I32" => Ok(Variant::I32),
                "I64" => Ok(Variant::I64),
                "I128" => Ok(Variant::I128),
                "U8" => Ok(Variant::U8),
                "U16" => Ok(Variant::U16),
                "U32" => Ok(Variant::U32),
                "U64" => Ok(Variant::U64),
                "U128" => Ok(Variant::U128),
                "F32" => Ok(Variant::F32),
                "F64" => Ok(Variant::F64),
                "Utf8" => Ok(Variant::Utf8),
                "Bytes" => Ok(Variant::Bytes),
                "FixedBytes" => Ok(Variant::FixedBytes),
                "Timestamp" => Ok(Variant::Timestamp),
                "Date" => Ok(Variant::Date),
                "DateTime" => Ok(Variant::DateTime),
                "Decimal" => Ok(Variant::Decimal),
                other => Err(E::unknown_variant(other, COLUMN_TYPE_VARIANTS)),
              }
            }

            fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
              match value {
                b"Bool" => Ok(Variant::Bool),
                b"I8" => Ok(Variant::I8),
                b"I16" => Ok(Variant::I16),
                b"I32" => Ok(Variant::I32),
                b"I64" => Ok(Variant::I64),
                b"I128" => Ok(Variant::I128),
                b"U8" => Ok(Variant::U8),
                b"U16" => Ok(Variant::U16),
                b"U32" => Ok(Variant::U32),
                b"U64" => Ok(Variant::U64),
                b"U128" => Ok(Variant::U128),
                b"F32" => Ok(Variant::F32),
                b"F64" => Ok(Variant::F64),
                b"Utf8" => Ok(Variant::Utf8),
                b"Bytes" => Ok(Variant::Bytes),
                b"FixedBytes" => Ok(Variant::FixedBytes),
                b"Timestamp" => Ok(Variant::Timestamp),
                b"Date" => Ok(Variant::Date),
                b"DateTime" => Ok(Variant::DateTime),
                b"Decimal" => Ok(Variant::Decimal),
                other => {
                  let text = core::str::from_utf8(other)
                    .map_err(|_| E::invalid_value(de::Unexpected::Bytes(other), &self))?;
                  Err(E::unknown_variant(text, COLUMN_TYPE_VARIANTS))
                }
              }
            }
          }

          deserializer.deserialize_identifier(VariantVisitor)
        }
      }

      struct TypeVisitor;

      impl<'de> Visitor<'de> for TypeVisitor {
        type Value = ColumnType;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
          formatter.write_str("enum ColumnType")
        }

        fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
          let (variant, access) = data.variant::<Variant>()?;
          match variant {
            Variant::Bool => {
              access.unit_variant()?;
              Ok(ColumnType::Bool)
            }
            Variant::I8 => {
              access.unit_variant()?;
              Ok(ColumnType::I8)
            }
            Variant::I16 => {
              access.unit_variant()?;
              Ok(ColumnType::I16)
            }
            Variant::I32 => {
              access.unit_variant()?;
              Ok(ColumnType::I32)
            }
            Variant::I64 => {
              access.unit_variant()?;
              Ok(ColumnType::I64)
            }
            Variant::I128 => {
              access.unit_variant()?;
              Ok(ColumnType::I128)
            }
            Variant::U8 => {
              access.unit_variant()?;
              Ok(ColumnType::U8)
            }
            Variant::U16 => {
              access.unit_variant()?;
              Ok(ColumnType::U16)
            }
            Variant::U32 => {
              access.unit_variant()?;
              Ok(ColumnType::U32)
            }
            Variant::U64 => {
              access.unit_variant()?;
              Ok(ColumnType::U64)
            }
            Variant::U128 => {
              access.unit_variant()?;
              Ok(ColumnType::U128)
            }
            Variant::F32 => {
              access.unit_variant()?;
              Ok(ColumnType::F32)
            }
            Variant::F64 => {
              access.unit_variant()?;
              Ok(ColumnType::F64)
            }
            Variant::Utf8 => {
              access.unit_variant()?;
              Ok(ColumnType::Utf8)
            }
            Variant::Bytes => {
              access.unit_variant()?;
              Ok(ColumnType::Bytes)
            }
            Variant::FixedBytes => access
              .newtype_variant::<usize>()
              .map(ColumnType::FixedBytes),
            Variant::Timestamp => {
              access.unit_variant()?;
              Ok(ColumnType::Timestamp)
            }
            Variant::Date => {
              access.unit_variant()?;
              Ok(ColumnType::Date)
            }
            Variant::DateTime => {
              access.unit_variant()?;
              Ok(ColumnType::DateTime)
            }
            Variant::Decimal => access
              .newtype_variant::<DecimalSpec>()
              .map(ColumnType::Decimal),
          }
        }
      }

      deserializer.deserialize_enum("ColumnType", COLUMN_TYPE_VARIANTS, TypeVisitor)
    }
  }

  const COLUMN_DEF_FIELDS: &[&str] = &["name", "column_type", "nullable"];

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl Serialize for ColumnDef {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      let mut state = serializer.serialize_struct("ColumnDef", COLUMN_DEF_FIELDS.len())?;
      state.serialize_field("name", &self.name)?;
      state.serialize_field("column_type", &self.column_type)?;
      state.serialize_field("nullable", &self.nullable)?;
      state.end()
    }
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(
    docsrs,
    doc(cfg(all(feature = "serde", any(feature = "std", feature = "alloc"))))
  )]
  impl<'de> Deserialize<'de> for ColumnDef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      use crate::name::ColumnName;

      enum Field {
        Name,
        ColumnType,
        Nullable,
        Ignore,
      }

      impl<'de> Deserialize<'de> for Field {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
          struct FieldVisitor;

          impl Visitor<'_> for FieldVisitor {
            type Value = Field;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
              formatter.write_str("`name`, `column_type`, or `nullable`")
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
              match value {
                0 => Ok(Field::Name),
                1 => Ok(Field::ColumnType),
                2 => Ok(Field::Nullable),
                _ => Ok(Field::Ignore),
              }
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
              match value {
                "name" => Ok(Field::Name),
                "column_type" => Ok(Field::ColumnType),
                "nullable" => Ok(Field::Nullable),
                _ => Ok(Field::Ignore),
              }
            }

            fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
              match value {
                b"name" => Ok(Field::Name),
                b"column_type" => Ok(Field::ColumnType),
                b"nullable" => Ok(Field::Nullable),
                _ => Ok(Field::Ignore),
              }
            }
          }

          deserializer.deserialize_identifier(FieldVisitor)
        }
      }

      struct ColumnDefVisitor;

      impl<'de> Visitor<'de> for ColumnDefVisitor {
        type Value = ColumnDef;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
          formatter.write_str("struct ColumnDef")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
          let name: ColumnName = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(0, &self))?;
          let column_type: ColumnType = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(1, &self))?;
          let nullable: bool = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(2, &self))?;
          Ok(ColumnDef::new(name, column_type).with_nullable(nullable))
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
          let mut name: Option<ColumnName> = None;
          let mut column_type: Option<ColumnType> = None;
          let mut nullable: Option<bool> = None;

          while let Some(key) = map.next_key::<Field>()? {
            match key {
              Field::Name => {
                if name.is_some() {
                  return Err(de::Error::duplicate_field("name"));
                }
                name = Some(map.next_value()?);
              }
              Field::ColumnType => {
                if column_type.is_some() {
                  return Err(de::Error::duplicate_field("column_type"));
                }
                column_type = Some(map.next_value()?);
              }
              Field::Nullable => {
                if nullable.is_some() {
                  return Err(de::Error::duplicate_field("nullable"));
                }
                nullable = Some(map.next_value()?);
              }
              Field::Ignore => {
                let _ = map.next_value::<IgnoredAny>()?;
              }
            }
          }

          let name = name.ok_or_else(|| de::Error::missing_field("name"))?;
          let column_type = column_type.ok_or_else(|| de::Error::missing_field("column_type"))?;
          let nullable = nullable.ok_or_else(|| de::Error::missing_field("nullable"))?;
          Ok(ColumnDef::new(name, column_type).with_nullable(nullable))
        }
      }

      deserializer.deserialize_struct("ColumnDef", COLUMN_DEF_FIELDS, ColumnDefVisitor)
    }
  }

  const SCHEMA_FIELDS: &[&str] = &["table", "columns"];

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl Serialize for RecordSchema {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      let mut state = serializer.serialize_struct("RecordSchema", SCHEMA_FIELDS.len())?;
      state.serialize_field("table", self.table())?;
      state.serialize_field("columns", self.columns())?;
      state.end()
    }
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(
    docsrs,
    doc(cfg(all(feature = "serde", any(feature = "std", feature = "alloc"))))
  )]
  impl<'de> Deserialize<'de> for RecordSchema {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      use crate::name::TableName;

      enum Field {
        Table,
        Columns,
        Ignore,
      }

      impl<'de> Deserialize<'de> for Field {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
          struct FieldVisitor;

          impl Visitor<'_> for FieldVisitor {
            type Value = Field;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
              formatter.write_str("`table` or `columns`")
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
              match value {
                0 => Ok(Field::Table),
                1 => Ok(Field::Columns),
                _ => Ok(Field::Ignore),
              }
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
              match value {
                "table" => Ok(Field::Table),
                "columns" => Ok(Field::Columns),
                _ => Ok(Field::Ignore),
              }
            }

            fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
              match value {
                b"table" => Ok(Field::Table),
                b"columns" => Ok(Field::Columns),
                _ => Ok(Field::Ignore),
              }
            }
          }

          deserializer.deserialize_identifier(FieldVisitor)
        }
      }

      struct SchemaVisitor;

      impl<'de> Visitor<'de> for SchemaVisitor {
        type Value = RecordSchema;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
          formatter.write_str("struct RecordSchema")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
          let table: TableName = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(0, &self))?;
          let columns: std::vec::Vec<ColumnDef> = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(1, &self))?;
          Ok(RecordSchema::from_owned(table, columns))
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
          let mut table: Option<TableName> = None;
          let mut columns: Option<std::vec::Vec<ColumnDef>> = None;

          while let Some(key) = map.next_key::<Field>()? {
            match key {
              Field::Table => {
                if table.is_some() {
                  return Err(de::Error::duplicate_field("table"));
                }
                table = Some(map.next_value()?);
              }
              Field::Columns => {
                if columns.is_some() {
                  return Err(de::Error::duplicate_field("columns"));
                }
                columns = Some(map.next_value()?);
              }
              Field::Ignore => {
                let _ = map.next_value::<IgnoredAny>()?;
              }
            }
          }

          let table = table.ok_or_else(|| de::Error::missing_field("table"))?;
          let columns = columns.ok_or_else(|| de::Error::missing_field("columns"))?;
          Ok(RecordSchema::from_owned(table, columns))
        }
      }

      deserializer.deserialize_struct("RecordSchema", SCHEMA_FIELDS, SchemaVisitor)
    }
  }
}

#[cfg(test)]
mod tests;
