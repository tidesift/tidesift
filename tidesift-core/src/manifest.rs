use core::fmt;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{format, string::String, vec::Vec};

use thiserror::Error;

#[cfg(any(feature = "std", feature = "alloc"))]
use crate::lifecycle::GapReason;
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::venue::{StorageLayer, StreamKind, VenueId};

const SECS_PER_DAY: i64 = 86_400;
const SECS_PER_HOUR: i64 = 3_600;
const NS_PER_SEC: i64 = 1_000_000_000;

/// Error returned when constructing an invalid [`HourPartition`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum PartitionError {
  /// Year is outside the supported Gregorian range (`1970..=9999`).
  #[error("partition year {0} out of range 1970..=9999")]
  InvalidYear(u16),
  /// Month is outside `1..=12`.
  #[error("partition month {0} out of range 1..=12")]
  InvalidMonth(u8),
  /// Day is outside the valid calendar days for the given year and month.
  #[error("partition day {day} invalid for {year:04}-{month:02}")]
  InvalidDay {
    /// Four-digit year.
    year: u16,
    /// One-based month.
    month: u8,
    /// Provided day.
    day: u8,
  },
  /// Hour is outside `0..=23`.
  #[error("partition hour {0} out of range 0..=23")]
  InvalidHour(u8),
  /// Unix timestamp precedes the Unix epoch (`1970-01-01T00:00:00Z`) or exceeds `9999-12-31`.
  #[error("unix timestamp {0} ns cannot be represented as a partition")]
  TimestampOutOfRange(i64),
}

/// Validated UTC calendar hour (`YYYY-MM-DD`, `HH`) used to partition object-storage keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HourPartition {
  year: u16,
  month: u8,
  day: u8,
  hour: u8,
}

impl HourPartition {
  /// Validates and constructs a UTC [`HourPartition`].
  pub const fn new(year: u16, month: u8, day: u8, hour: u8) -> Result<Self, PartitionError> {
    if !matches!(year, 1970..=9999) {
      return Err(PartitionError::InvalidYear(year));
    }
    if !matches!(month, 1..=12) {
      return Err(PartitionError::InvalidMonth(month));
    }
    let max_day = days_in_month(year, month);
    if day == 0 || day > max_day {
      return Err(PartitionError::InvalidDay { year, month, day });
    }
    if hour > 23 {
      return Err(PartitionError::InvalidHour(hour));
    }
    Ok(Self {
      year,
      month,
      day,
      hour,
    })
  }

  /// Derives the UTC [`HourPartition`] for a non-negative Unix timestamp in nanoseconds.
  ///
  /// Uses Howard Hinnant's civil-from-days algorithm so it remains pure `no_std` and `const`.
  pub const fn from_unix_ns(ts_ns: i64) -> Result<Self, PartitionError> {
    if ts_ns < 0 {
      return Err(PartitionError::TimestampOutOfRange(ts_ns));
    }
    let secs = ts_ns / NS_PER_SEC;
    let days = secs / SECS_PER_DAY;
    let hour = ((secs % SECS_PER_DAY) / SECS_PER_HOUR) as u8;

    let z = days + 719_468;
    let era = z / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year_i64 = y + if m <= 2 { 1 } else { 0 };
    if !matches!(year_i64, 1970..=9999) {
      return Err(PartitionError::TimestampOutOfRange(ts_ns));
    }
    Self::new(year_i64 as u16, m as u8, d as u8, hour)
  }

  /// UTC year (`1970..=9999`).
  #[inline]
  #[must_use]
  pub const fn year(&self) -> u16 {
    self.year
  }

  /// UTC month (`1..=12`).
  #[inline]
  #[must_use]
  pub const fn month(&self) -> u8 {
    self.month
  }

  /// UTC day of month (`1..=31`).
  #[inline]
  #[must_use]
  pub const fn day(&self) -> u8 {
    self.day
  }

  /// UTC hour of day (`0..=23`).
  #[inline]
  #[must_use]
  pub const fn hour(&self) -> u8 {
    self.hour
  }
}

impl fmt::Display for HourPartition {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
      f,
      "{:04}-{:02}-{:02}T{:02}Z",
      self.year, self.month, self.day, self.hour
    )
  }
}

const fn is_leap_year(year: u16) -> bool {
  (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

const fn days_in_month(year: u16, month: u8) -> u8 {
  match month {
    1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
    4 | 6 | 9 | 11 => 30,
    2 => {
      if is_leap_year(year) {
        29
      } else {
        28
      }
    }
    _ => 0,
  }
}

/// Builds the immutable micro-batch staging path under `v1/raw_parts/...`:
/// `v1/raw_parts/layer={layer}/table={table}/venue={venue}/dt={YYYY-MM-DD}/hr={HH}/part-{first}-{last}-{archiver}-{seq}.parquet`.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[allow(clippy::too_many_arguments)] // All 8 path components are mandatory in the v1 immutable key contract.
#[must_use]
pub fn raw_part_path(
  layer: StorageLayer,
  stream: StreamKind,
  venue: VenueId,
  partition: HourPartition,
  first_ts_ns: i64,
  last_ts_ns: i64,
  archiver_id: &str,
  seq: u64,
) -> String {
  format!(
    "v1/raw_parts/layer={}/table={}/venue={}/dt={:04}-{:02}-{:02}/hr={:02}/part-{}-{}-{}-{}.parquet",
    layer.as_str(),
    stream.table_name(),
    venue.slug(),
    partition.year(),
    partition.month(),
    partition.day(),
    partition.hour(),
    first_ts_ns,
    last_ts_ns,
    archiver_id,
    seq,
  )
}

/// Builds the compacted hourly published Parquet path under `v1/published/...`:
/// `v1/published/layer={layer}/table={table}/venue={venue}/dt={YYYY-MM-DD}/part-{HH}.parquet`.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[must_use]
pub fn published_part_path(
  layer: StorageLayer,
  stream: StreamKind,
  venue: VenueId,
  partition: HourPartition,
) -> String {
  format!(
    "v1/published/layer={}/table={}/venue={}/dt={:04}-{:02}-{:02}/part-{:02}.parquet",
    layer.as_str(),
    stream.table_name(),
    venue.slug(),
    partition.year(),
    partition.month(),
    partition.day(),
    partition.hour(),
  )
}

/// Builds the atomic hourly audit manifest path under `v1/published/...`:
/// `v1/published/layer={layer}/table={table}/venue={venue}/dt={YYYY-MM-DD}/_manifest-{HH}.json`.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[must_use]
pub fn manifest_path(
  layer: StorageLayer,
  stream: StreamKind,
  venue: VenueId,
  partition: HourPartition,
) -> String {
  format!(
    "v1/published/layer={}/table={}/venue={}/dt={:04}-{:02}-{:02}/_manifest-{:02}.json",
    layer.as_str(),
    stream.table_name(),
    venue.slug(),
    partition.year(),
    partition.month(),
    partition.day(),
    partition.hour(),
  )
}

/// Gap audit entry stored inside [`HourManifest`].
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GapRecord {
  from_ts_ns: i64,
  to_ts_ns: i64,
  reason: GapReason,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl GapRecord {
  /// Creates a new [`GapRecord`].
  #[inline]
  #[must_use]
  pub const fn new(from_ts_ns: i64, to_ts_ns: i64, reason: GapReason) -> Self {
    Self {
      from_ts_ns,
      to_ts_ns,
      reason,
    }
  }

  /// Gap start timestamp in Unix nanoseconds.
  #[inline]
  #[must_use]
  pub const fn from_ts_ns(&self) -> i64 {
    self.from_ts_ns
  }

  /// Gap end timestamp in Unix nanoseconds.
  #[inline]
  #[must_use]
  pub const fn to_ts_ns(&self) -> i64 {
    self.to_ts_ns
  }

  /// Structured gap cause.
  #[inline]
  #[must_use]
  pub const fn reason(&self) -> GapReason {
    self.reason
  }
}

/// Atomic hourly dataset commit manifest (`_manifest-{HH}.json`) emitted by `tidesift-compactor`
/// only after the published Parquet file upload succeeds.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HourManifest {
  schema_version: u16,
  layer: StorageLayer,
  venue: VenueId,
  stream: StreamKind,
  partition: HourPartition,
  row_count: u64,
  deduped_rows: u64,
  first_exchange_ts_ns: Option<i64>,
  last_exchange_ts_ns: Option<i64>,
  coverage_pct: f64,
  gap_events: Vec<GapRecord>,
  reset_epochs: Vec<u64>,
  sha256: String,
  compacted_at_ns: i64,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl HourManifest {
  /// Creates a new [`HourManifest`].
  #[allow(clippy::too_many_arguments)] // Direct constructor for the full hourly audit manifest record.
  #[must_use]
  pub const fn new(
    schema_version: u16,
    layer: StorageLayer,
    venue: VenueId,
    stream: StreamKind,
    partition: HourPartition,
    row_count: u64,
    deduped_rows: u64,
    first_exchange_ts_ns: Option<i64>,
    last_exchange_ts_ns: Option<i64>,
    coverage_pct: f64,
    gap_events: Vec<GapRecord>,
    reset_epochs: Vec<u64>,
    sha256: String,
    compacted_at_ns: i64,
  ) -> Self {
    Self {
      schema_version,
      layer,
      venue,
      stream,
      partition,
      row_count,
      deduped_rows,
      first_exchange_ts_ns,
      last_exchange_ts_ns,
      coverage_pct,
      gap_events,
      reset_epochs,
      sha256,
      compacted_at_ns,
    }
  }

  /// Schema version tag.
  #[inline]
  #[must_use]
  pub const fn schema_version(&self) -> u16 {
    self.schema_version
  }

  /// Storage tier (`raw_wire` or `canonical`).
  #[inline]
  #[must_use]
  pub const fn layer(&self) -> StorageLayer {
    self.layer
  }

  /// Venue covered by this manifest.
  #[inline]
  #[must_use]
  pub const fn venue(&self) -> VenueId {
    self.venue
  }

  /// Stream/table covered by this manifest.
  #[inline]
  #[must_use]
  pub const fn stream(&self) -> StreamKind {
    self.stream
  }

  /// UTC hour partition covered by this manifest.
  #[inline]
  #[must_use]
  pub const fn partition(&self) -> HourPartition {
    self.partition
  }

  /// Total rows written into the compacted published Parquet file.
  #[inline]
  #[must_use]
  pub const fn row_count(&self) -> u64 {
    self.row_count
  }

  /// Number of overlapping duplicate rows removed during compaction.
  #[inline]
  #[must_use]
  pub const fn deduped_rows(&self) -> u64 {
    self.deduped_rows
  }

  /// Earliest exchange timestamp in the hour (`None` when `row_count == 0`).
  #[inline]
  #[must_use]
  pub const fn first_exchange_ts_ns(&self) -> Option<i64> {
    self.first_exchange_ts_ns
  }

  /// Latest exchange timestamp in the hour (`None` when `row_count == 0`).
  #[inline]
  #[must_use]
  pub const fn last_exchange_ts_ns(&self) -> Option<i64> {
    self.last_exchange_ts_ns
  }

  /// Percentage of the hour without recorded continuity gaps (`0.0..=100.0`).
  #[inline]
  #[must_use]
  pub const fn coverage_pct(&self) -> f64 {
    self.coverage_pct
  }

  /// Continuity gaps recorded during this hour.
  #[inline]
  #[must_use]
  pub fn gap_events(&self) -> &[GapRecord] {
    &self.gap_events
  }

  /// Distinct reconnect/resync epochs observed during this hour.
  #[inline]
  #[must_use]
  pub fn reset_epochs(&self) -> &[u64] {
    &self.reset_epochs
  }

  /// Lowercase hexadecimal SHA-256 checksum of the published Parquet file.
  #[inline]
  #[must_use]
  pub fn sha256(&self) -> &str {
    &self.sha256
  }

  /// Unix nanosecond timestamp when compaction completed.
  #[inline]
  #[must_use]
  pub const fn compacted_at_ns(&self) -> i64 {
    self.compacted_at_ns
  }
}
