use thiserror::Error;

/// Exact encoded byte length of [`FrameHeader`] (one 64-byte CPU cache line).
pub const HEADER_LEN: usize = 64;

/// Initial wire schema version carried in the upper bits of [`FrameFlags`].
pub const SCHEMA_VERSION_V1: u16 = 1;

const FLAG_HAS_VENUE_SEQ: u16 = 1 << 0;
const FLAG_IS_RAW_BYTES: u16 = 1 << 1;
const FLAG_COMPRESSED: u16 = 1 << 2;
const SCHEMA_VERSION_SHIFT: u32 = 3;
const SCHEMA_VERSION_MASK: u16 = 0x1FFF;

/// Computes the canonical 64-bit `xxh3` payload digest used for cross-feed deduplication.
#[inline]
#[must_use]
pub const fn payload_hash64(payload: &[u8]) -> u64 {
  xxhash_rust::const_xxh3::xxh3_64(payload)
}

/// Wire discriminant identifying the payload carried after a [`FrameHeader`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[repr(u16)]
#[non_exhaustive]
pub enum FrameKind {
  /// Unparsed raw venue WebSocket or REST payload bytes (Bronze layer).
  RawWire = 1,
  /// Normalized individual trade execution.
  Trade = 2,
  /// Normalized full or top-N L2 order-book snapshot.
  L2Snapshot = 3,
  /// Normalized incremental L2 order-book level update.
  L2Delta = 4,
  /// Normalized funding rate, mark/index price, and open interest update.
  FundingOi = 5,
  /// Normalized liquidation event.
  Liquidation = 6,
  /// Normalized instrument metadata snapshot or listing update.
  Instrument = 7,
  /// Liveness heartbeat emitted by an upstream collector or feed shard.
  Heartbeat = 8,
  /// Explicit continuity-gap marker emitted on disconnect, sequence jump, or ring overflow.
  GapMarker = 9,
  /// Explicit epoch reset marker emitted on reconnect or order-book resynchronization.
  ResetEpoch = 10,
}

impl FrameKind {
  /// Returns the little-endian wire `u16` tag for this frame kind.
  #[inline]
  #[must_use]
  pub const fn as_u16(self) -> u16 {
    self as u16
  }

  /// Decodes a wire `u16` tag into a [`FrameKind`].
  #[inline]
  pub const fn from_u16(value: u16) -> Result<Self, FrameHeaderError> {
    match value {
      1 => Ok(Self::RawWire),
      2 => Ok(Self::Trade),
      3 => Ok(Self::L2Snapshot),
      4 => Ok(Self::L2Delta),
      5 => Ok(Self::FundingOi),
      6 => Ok(Self::Liquidation),
      7 => Ok(Self::Instrument),
      8 => Ok(Self::Heartbeat),
      9 => Ok(Self::GapMarker),
      10 => Ok(Self::ResetEpoch),
      other => Err(FrameHeaderError::UnknownFrameKind(other)),
    }
  }
}

impl TryFrom<u16> for FrameKind {
  type Error = FrameHeaderError;

  #[inline]
  fn try_from(value: u16) -> Result<Self, Self::Error> {
    Self::from_u16(value)
  }
}

impl From<FrameKind> for u16 {
  #[inline]
  fn from(kind: FrameKind) -> Self {
    kind.as_u16()
  }
}

/// Packed 16-bit flag word carried in [`FrameHeader`].
///
/// Layout:
/// - bit 0: `HAS_VENUE_SEQ`
/// - bit 1: `IS_RAW_BYTES`
/// - bit 2: `COMPRESSED`
/// - bits 3..15: 13-bit schema version (`0..=8191`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FrameFlags(u16);

impl FrameFlags {
  /// Creates an empty flag word with schema version `0` and all feature bits cleared.
  #[inline]
  #[must_use]
  pub const fn empty() -> Self {
    Self(0)
  }

  /// Creates a flag word initialized with [`SCHEMA_VERSION_V1`] and all feature bits cleared.
  #[inline]
  #[must_use]
  pub const fn v1() -> Self {
    Self::empty().with_schema_version(SCHEMA_VERSION_V1)
  }

  /// Wraps a raw `u16` wire flag value without altering any bits.
  #[inline]
  #[must_use]
  pub const fn from_bits(bits: u16) -> Self {
    Self(bits)
  }

  /// Returns the underlying `u16` bit representation.
  #[inline]
  #[must_use]
  pub const fn bits(self) -> u16 {
    self.0
  }

  /// Sets or clears the `HAS_VENUE_SEQ` flag (bit 0).
  #[inline]
  #[must_use]
  pub const fn with_venue_seq(self, enabled: bool) -> Self {
    if enabled {
      Self(self.0 | FLAG_HAS_VENUE_SEQ)
    } else {
      Self(self.0 & !FLAG_HAS_VENUE_SEQ)
    }
  }

  /// Sets or clears the `IS_RAW_BYTES` flag (bit 1).
  #[inline]
  #[must_use]
  pub const fn with_raw_bytes(self, enabled: bool) -> Self {
    if enabled {
      Self(self.0 | FLAG_IS_RAW_BYTES)
    } else {
      Self(self.0 & !FLAG_IS_RAW_BYTES)
    }
  }

  /// Sets or clears the `COMPRESSED` flag (bit 2).
  #[inline]
  #[must_use]
  pub const fn with_compressed(self, enabled: bool) -> Self {
    if enabled {
      Self(self.0 | FLAG_COMPRESSED)
    } else {
      Self(self.0 & !FLAG_COMPRESSED)
    }
  }

  /// Encodes a 13-bit schema version (`version & 0x1FFF`) into bits 3..15.
  #[inline]
  #[must_use]
  pub const fn with_schema_version(self, version: u16) -> Self {
    let low = self.0 & ((1 << SCHEMA_VERSION_SHIFT) - 1);
    let shifted = (version & SCHEMA_VERSION_MASK) << SCHEMA_VERSION_SHIFT;
    Self(low | shifted)
  }

  /// Returns `true` when the frame carries an authoritative exchange sequence number.
  #[inline]
  #[must_use]
  pub const fn has_venue_seq(self) -> bool {
    (self.0 & FLAG_HAS_VENUE_SEQ) != 0
  }

  /// Returns `true` when the payload contains raw, unparsed venue wire bytes.
  #[inline]
  #[must_use]
  pub const fn is_raw_bytes(self) -> bool {
    (self.0 & FLAG_IS_RAW_BYTES) != 0
  }

  /// Returns `true` when the payload bytes are compressed.
  #[inline]
  #[must_use]
  pub const fn is_compressed(self) -> bool {
    (self.0 & FLAG_COMPRESSED) != 0
  }

  /// Returns the 13-bit schema version stored in bits 3..15.
  #[inline]
  #[must_use]
  pub const fn schema_version(self) -> u16 {
    (self.0 >> SCHEMA_VERSION_SHIFT) & SCHEMA_VERSION_MASK
  }
}

/// Errors returned while decoding a 64-byte [`FrameHeader`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum FrameHeaderError {
  /// The input byte slice was shorter than [`HEADER_LEN`] (64 bytes).
  #[error("frame header requires {HEADER_LEN} bytes, got {actual}")]
  BufferTooShort {
    /// Actual length of the provided slice.
    actual: usize,
  },
  /// The 2-byte `kind` field did not match any known [`FrameKind`].
  #[error("unknown frame kind discriminant: {0}")]
  UnknownFrameKind(u16),
}

/// Fixed 64-byte little-endian cache-line frame header shared by local WAL segments,
/// `tidesift` archivers, and `tideflow` real-time ring buses.
///
/// Wire layout (little-endian):
/// - `0..4`: `payload_len: u32`
/// - `4..6`: `kind: u16` ([`FrameKind`])
/// - `6..8`: `flags: u16` ([`FrameFlags`])
/// - `8..10`: `venue_id: u16`
/// - `10..12`: `channel_id: u16`
/// - `12..16`: `instrument_id: u32`
/// - `16..24`: `feed_seq: u64`
/// - `24..32`: `exchange_ts_ns: i64`
/// - `32..40`: `recv_ts_ns: i64`
/// - `40..48`: `venue_seq: u64`
/// - `48..56`: `payload_hash64: u64`
/// - `56..64`: `epoch_id: u64`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FrameHeader {
  payload_len: u32,
  kind: FrameKind,
  flags: FrameFlags,
  venue_id: u16,
  channel_id: u16,
  instrument_id: u32,
  feed_seq: u64,
  exchange_ts_ns: i64,
  recv_ts_ns: i64,
  venue_seq: u64,
  payload_hash64: u64,
  epoch_id: u64,
}

impl FrameHeader {
  /// Creates a new [`FrameHeader`] with explicit wire fields.
  #[allow(clippy::too_many_arguments)] // Fixed 12-field 64-byte wire header layout.
  #[inline]
  #[must_use]
  pub const fn new(
    payload_len: u32,
    kind: FrameKind,
    flags: FrameFlags,
    venue_id: u16,
    channel_id: u16,
    instrument_id: u32,
    feed_seq: u64,
    exchange_ts_ns: i64,
    recv_ts_ns: i64,
    venue_seq: u64,
    payload_hash64: u64,
    epoch_id: u64,
  ) -> Self {
    Self {
      payload_len,
      kind,
      flags,
      venue_id,
      channel_id,
      instrument_id,
      feed_seq,
      exchange_ts_ns,
      recv_ts_ns,
      venue_seq,
      payload_hash64,
      epoch_id,
    }
  }

  /// Byte length of the payload immediately following this header.
  #[inline]
  #[must_use]
  pub const fn payload_len(&self) -> u32 {
    self.payload_len
  }

  /// Discriminant of the payload carried by this frame.
  #[inline]
  #[must_use]
  pub const fn kind(&self) -> FrameKind {
    self.kind
  }

  /// Packed flags and schema version bits.
  #[inline]
  #[must_use]
  pub const fn flags(&self) -> FrameFlags {
    self.flags
  }

  /// Compact wire venue identifier (`0` if unspecified).
  #[inline]
  #[must_use]
  pub const fn venue_id(&self) -> u16 {
    self.venue_id
  }

  /// Compact wire channel/stream identifier (`0` if unspecified).
  #[inline]
  #[must_use]
  pub const fn channel_id(&self) -> u16 {
    self.channel_id
  }

  /// Compact interned instrument handle (`0` for global or untyped frames).
  #[inline]
  #[must_use]
  pub const fn instrument_id(&self) -> u32 {
    self.instrument_id
  }

  /// Monotonically increasing sequence number assigned by the producing collector or shard.
  #[inline]
  #[must_use]
  pub const fn feed_seq(&self) -> u64 {
    self.feed_seq
  }

  /// Exchange-reported event timestamp in Unix nanoseconds (`0` if absent).
  #[inline]
  #[must_use]
  pub const fn exchange_ts_ns(&self) -> i64 {
    self.exchange_ts_ns
  }

  /// Local receive timestamp in Unix nanoseconds.
  #[inline]
  #[must_use]
  pub const fn recv_ts_ns(&self) -> i64 {
    self.recv_ts_ns
  }

  /// Exchange-native sequence number (`0` when `flags().has_venue_seq()` is `false`).
  #[inline]
  #[must_use]
  pub const fn venue_seq(&self) -> u64 {
    self.venue_seq
  }

  /// 64-bit `xxh3` digest of the payload bytes.
  #[inline]
  #[must_use]
  pub const fn payload_hash64(&self) -> u64 {
    self.payload_hash64
  }

  /// Connection or snapshot-resynchronization epoch identifier.
  #[inline]
  #[must_use]
  pub const fn epoch_id(&self) -> u64 {
    self.epoch_id
  }

  /// Encodes this header into a caller-provided 64-byte little-endian buffer without allocation.
  #[inline]
  pub fn encode_into(&self, dst: &mut [u8; HEADER_LEN]) {
    dst[0..4].copy_from_slice(&self.payload_len.to_le_bytes());
    dst[4..6].copy_from_slice(&self.kind.as_u16().to_le_bytes());
    dst[6..8].copy_from_slice(&self.flags.bits().to_le_bytes());
    dst[8..10].copy_from_slice(&self.venue_id.to_le_bytes());
    dst[10..12].copy_from_slice(&self.channel_id.to_le_bytes());
    dst[12..16].copy_from_slice(&self.instrument_id.to_le_bytes());
    dst[16..24].copy_from_slice(&self.feed_seq.to_le_bytes());
    dst[24..32].copy_from_slice(&self.exchange_ts_ns.to_le_bytes());
    dst[32..40].copy_from_slice(&self.recv_ts_ns.to_le_bytes());
    dst[40..48].copy_from_slice(&self.venue_seq.to_le_bytes());
    dst[48..56].copy_from_slice(&self.payload_hash64.to_le_bytes());
    dst[56..64].copy_from_slice(&self.epoch_id.to_le_bytes());
  }

  /// Returns this header encoded as a 64-byte little-endian array.
  #[inline]
  #[must_use]
  pub fn to_bytes(&self) -> [u8; HEADER_LEN] {
    let mut out = [0u8; HEADER_LEN];
    self.encode_into(&mut out);
    out
  }

  /// Decodes a [`FrameHeader`] from the leading 64 bytes of `src`.
  pub fn decode(src: &[u8]) -> Result<Self, FrameHeaderError> {
    if src.len() < HEADER_LEN {
      return Err(FrameHeaderError::BufferTooShort { actual: src.len() });
    }
    let payload_len = u32::from_le_bytes([src[0], src[1], src[2], src[3]]);
    let kind = FrameKind::from_u16(u16::from_le_bytes([src[4], src[5]]))?;
    let flags = FrameFlags::from_bits(u16::from_le_bytes([src[6], src[7]]));
    let venue_id = u16::from_le_bytes([src[8], src[9]]);
    let channel_id = u16::from_le_bytes([src[10], src[11]]);
    let instrument_id = u32::from_le_bytes([src[12], src[13], src[14], src[15]]);
    let feed_seq = u64::from_le_bytes([
      src[16], src[17], src[18], src[19], src[20], src[21], src[22], src[23],
    ]);
    let exchange_ts_ns = i64::from_le_bytes([
      src[24], src[25], src[26], src[27], src[28], src[29], src[30], src[31],
    ]);
    let recv_ts_ns = i64::from_le_bytes([
      src[32], src[33], src[34], src[35], src[36], src[37], src[38], src[39],
    ]);
    let venue_seq = u64::from_le_bytes([
      src[40], src[41], src[42], src[43], src[44], src[45], src[46], src[47],
    ]);
    let payload_hash64 = u64::from_le_bytes([
      src[48], src[49], src[50], src[51], src[52], src[53], src[54], src[55],
    ]);
    let epoch_id = u64::from_le_bytes([
      src[56], src[57], src[58], src[59], src[60], src[61], src[62], src[63],
    ]);
    Ok(Self {
      payload_len,
      kind,
      flags,
      venue_id,
      channel_id,
      instrument_id,
      feed_seq,
      exchange_ts_ns,
      recv_ts_ns,
      venue_seq,
      payload_hash64,
      epoch_id,
    })
  }
}
