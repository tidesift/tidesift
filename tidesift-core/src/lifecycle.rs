use crate::venue::{StreamKind, VenueId};

/// Deterministic market event ordering tuple replacing blockchain `(block_number, log_index)`.
///
/// Ordered lexicographically by `(exchange_ts_ns, venue_seq, feed_seq)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MarketOrder {
  exchange_ts_ns: i64,
  venue_seq: u64,
  feed_seq: u64,
}

impl MarketOrder {
  /// Creates a new [`MarketOrder`].
  #[inline]
  #[must_use]
  pub const fn new(exchange_ts_ns: i64, venue_seq: u64, feed_seq: u64) -> Self {
    Self {
      exchange_ts_ns,
      venue_seq,
      feed_seq,
    }
  }

  /// Exchange-reported timestamp in Unix nanoseconds.
  #[inline]
  #[must_use]
  pub const fn exchange_ts_ns(&self) -> i64 {
    self.exchange_ts_ns
  }

  /// Exchange-native sequence number (`0` for unsequenced feeds).
  #[inline]
  #[must_use]
  pub const fn venue_seq(&self) -> u64 {
    self.venue_seq
  }

  /// Monotonic collector or feed shard sequence number.
  #[inline]
  #[must_use]
  pub const fn feed_seq(&self) -> u64 {
    self.feed_seq
  }
}

/// Three-class deduplication key used both by active-active A/B feed arbitration and by
/// idempotent hourly Parquet compaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "class", rename_all = "snake_case"))]
pub enum DedupKey {
  /// Class A: feeds providing a strictly monotonic exchange sequence number.
  VenueSeq {
    /// Authoritative venue sequence number.
    venue_seq: u64,
  },
  /// Class B: timestamped feeds without per-message sequence numbers (e.g. Hyperliquid WS).
  TsHash {
    /// Exchange-reported timestamp in Unix nanoseconds.
    exchange_ts_ns: i64,
    /// 64-bit `xxh3` payload digest distinguishing distinct same-millisecond updates.
    payload_hash64: u64,
  },
  /// Class C: periodic REST polling snapshots deduplicated by exchange/snapshot timestamp.
  PollSnapshot {
    /// Snapshot timestamp in Unix nanoseconds.
    snapshot_ts_ns: i64,
  },
}

/// Root cause recorded in a [`GapMarker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[non_exhaustive]
pub enum GapReason {
  /// Upstream WebSocket connection dropped or timed out.
  WsDisconnected,
  /// Exchange sequence number jumped past the expected next value.
  SequenceJump,
  /// Lossless downstream ring buffer overflowed under extreme backpressure.
  RingOverflow,
  /// Exchange timestamps stepped backwards beyond the allowed drift guard.
  ClockStep,
  /// Venue entered scheduled or unscheduled maintenance.
  UpstreamMaintenance,
  /// Collector or archiver process restarted without overlapping blue-green coverage.
  Restart,
}

/// Explicit continuity-gap event emitted into raw streams and hourly audit manifests whenever
/// data continuity cannot be mathematically guaranteed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GapMarker {
  venue: VenueId,
  stream: StreamKind,
  epoch_id: u64,
  from_ts_ns: i64,
  to_ts_ns: i64,
  dropped_frames: u64,
  reason: GapReason,
}

impl GapMarker {
  /// Creates a new [`GapMarker`].
  #[inline]
  #[must_use]
  pub const fn new(
    venue: VenueId,
    stream: StreamKind,
    epoch_id: u64,
    from_ts_ns: i64,
    to_ts_ns: i64,
    dropped_frames: u64,
    reason: GapReason,
  ) -> Self {
    Self {
      venue,
      stream,
      epoch_id,
      from_ts_ns,
      to_ts_ns,
      dropped_frames,
      reason,
    }
  }

  /// Affected venue.
  #[inline]
  #[must_use]
  pub const fn venue(&self) -> VenueId {
    self.venue
  }

  /// Affected stream.
  #[inline]
  #[must_use]
  pub const fn stream(&self) -> StreamKind {
    self.stream
  }

  /// Epoch during which the gap occurred.
  #[inline]
  #[must_use]
  pub const fn epoch_id(&self) -> u64 {
    self.epoch_id
  }

  /// Start timestamp of the continuity gap in Unix nanoseconds.
  #[inline]
  #[must_use]
  pub const fn from_ts_ns(&self) -> i64 {
    self.from_ts_ns
  }

  /// End timestamp of the continuity gap in Unix nanoseconds.
  #[inline]
  #[must_use]
  pub const fn to_ts_ns(&self) -> i64 {
    self.to_ts_ns
  }

  /// Known count of dropped frames (`0` when unknown, e.g. on an unsequenced disconnect).
  #[inline]
  #[must_use]
  pub const fn dropped_frames(&self) -> u64 {
    self.dropped_frames
  }

  /// Structured root cause of the gap.
  #[inline]
  #[must_use]
  pub const fn reason(&self) -> GapReason {
    self.reason
  }
}

/// First-class epoch transition event emitted on WebSocket reconnect, clock-step reset, or
/// snapshot baseline realignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EpochBoundary {
  venue: VenueId,
  previous_epoch_id: u64,
  new_epoch_id: u64,
  recv_ts_ns: i64,
}

impl EpochBoundary {
  /// Creates a new [`EpochBoundary`].
  #[inline]
  #[must_use]
  pub const fn new(
    venue: VenueId,
    previous_epoch_id: u64,
    new_epoch_id: u64,
    recv_ts_ns: i64,
  ) -> Self {
    Self {
      venue,
      previous_epoch_id,
      new_epoch_id,
      recv_ts_ns,
    }
  }

  /// Venue whose stream epoch advanced.
  #[inline]
  #[must_use]
  pub const fn venue(&self) -> VenueId {
    self.venue
  }

  /// Previous epoch identifier (`0` on initial connect).
  #[inline]
  #[must_use]
  pub const fn previous_epoch_id(&self) -> u64 {
    self.previous_epoch_id
  }

  /// Newly active epoch identifier.
  #[inline]
  #[must_use]
  pub const fn new_epoch_id(&self) -> u64 {
    self.new_epoch_id
  }

  /// Local receive timestamp of the boundary in Unix nanoseconds.
  #[inline]
  #[must_use]
  pub const fn recv_ts_ns(&self) -> i64 {
    self.recv_ts_ns
  }
}

/// Marker indicating that an L2 order book was re-baselined from an authoritative snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BookResync {
  venue: VenueId,
  instrument_id: u32,
  epoch_id: u64,
  snapshot_venue_seq: u64,
  recv_ts_ns: i64,
}

impl BookResync {
  /// Creates a new [`BookResync`] marker.
  #[inline]
  #[must_use]
  pub const fn new(
    venue: VenueId,
    instrument_id: u32,
    epoch_id: u64,
    snapshot_venue_seq: u64,
    recv_ts_ns: i64,
  ) -> Self {
    Self {
      venue,
      instrument_id,
      epoch_id,
      snapshot_venue_seq,
      recv_ts_ns,
    }
  }

  /// Venue owning the order book.
  #[inline]
  #[must_use]
  pub const fn venue(&self) -> VenueId {
    self.venue
  }

  /// Compact instrument handle whose book was resynchronized.
  #[inline]
  #[must_use]
  pub const fn instrument_id(&self) -> u32 {
    self.instrument_id
  }

  /// Active epoch associated with the resynchronized book.
  #[inline]
  #[must_use]
  pub const fn epoch_id(&self) -> u64 {
    self.epoch_id
  }

  /// Sequence number of the baseline snapshot (`0` if unsequenced).
  #[inline]
  #[must_use]
  pub const fn snapshot_venue_seq(&self) -> u64 {
    self.snapshot_venue_seq
  }

  /// Local receive timestamp of the resync in Unix nanoseconds.
  #[inline]
  #[must_use]
  pub const fn recv_ts_ns(&self) -> i64 {
    self.recv_ts_ns
  }
}
