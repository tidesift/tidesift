#[cfg(any(feature = "std", feature = "alloc"))]
use std::{string::String, vec::Vec};

/// Order-book or trade side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[repr(u8)]
pub enum Side {
  /// Buy / bid side.
  Bid = 0,
  /// Sell / ask side.
  Ask = 1,
}

impl Side {
  /// Returns the compact `u8` representation (`0` for bid, `1` for ask).
  #[inline]
  #[must_use]
  pub const fn as_u8(self) -> u8 {
    self as u8
  }

  /// Returns `"bid"` or `"ask"`.
  #[inline]
  #[must_use]
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::Bid => "bid",
      Self::Ask => "ask",
    }
  }
}

/// Kind of record stored inside the Bronze `layer=raw_wire` archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[repr(u8)]
#[non_exhaustive]
pub enum RawWireKind {
  /// Raw WebSocket text or binary message from the venue.
  WsMessage = 1,
  /// Raw REST snapshot response body from the venue.
  RestSnapshot = 2,
  /// Continuity gap start boundary.
  GapStart = 3,
  /// Continuity gap end boundary.
  GapEnd = 4,
  /// Connection or snapshot epoch reset boundary.
  ResetEpoch = 5,
}

impl RawWireKind {
  /// Returns the compact `u8` column discriminant.
  #[inline]
  #[must_use]
  pub const fn as_u8(self) -> u8 {
    self as u8
  }
}

/// Bronze-layer lossless wire envelope carrying unparsed exchange payload bytes for
/// future `QuickSync`-style historical replay.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RawWireRecord {
  recv_ts_ns: i64,
  exchange_ts_ns: i64,
  venue_seq: u64,
  epoch_id: u64,
  channel: String,
  symbol: Option<String>,
  kind: RawWireKind,
  payload_hash64: u64,
  raw_bytes: Vec<u8>,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl RawWireRecord {
  /// Creates a new [`RawWireRecord`], computing `payload_hash64` from `raw_bytes`.
  #[allow(clippy::too_many_arguments)] // Direct constructor for the Bronze raw-wire envelope columns.
  #[must_use]
  pub fn new(
    recv_ts_ns: i64,
    exchange_ts_ns: i64,
    venue_seq: u64,
    epoch_id: u64,
    channel: String,
    symbol: Option<String>,
    kind: RawWireKind,
    raw_bytes: Vec<u8>,
  ) -> Self {
    let payload_hash64 = crate::frame::payload_hash64(&raw_bytes);
    Self {
      recv_ts_ns,
      exchange_ts_ns,
      venue_seq,
      epoch_id,
      channel,
      symbol,
      kind,
      payload_hash64,
      raw_bytes,
    }
  }

  /// Local receive timestamp in Unix nanoseconds.
  #[inline]
  #[must_use]
  pub const fn recv_ts_ns(&self) -> i64 {
    self.recv_ts_ns
  }

  /// Exchange timestamp in Unix nanoseconds (`0` if unavailable).
  #[inline]
  #[must_use]
  pub const fn exchange_ts_ns(&self) -> i64 {
    self.exchange_ts_ns
  }

  /// Exchange-native sequence number (`0` if unsequenced).
  #[inline]
  #[must_use]
  pub const fn venue_seq(&self) -> u64 {
    self.venue_seq
  }

  /// Active connection/resync epoch.
  #[inline]
  #[must_use]
  pub const fn epoch_id(&self) -> u64 {
    self.epoch_id
  }

  /// Venue stream/channel name.
  #[inline]
  #[must_use]
  pub fn channel(&self) -> &str {
    &self.channel
  }

  /// Optional symbol extracted from the envelope without full payload deserialization.
  #[inline]
  #[must_use]
  pub fn symbol(&self) -> Option<&str> {
    self.symbol.as_deref()
  }

  /// Bronze wire record kind.
  #[inline]
  #[must_use]
  pub const fn kind(&self) -> RawWireKind {
    self.kind
  }

  /// 64-bit `xxh3` digest of `raw_bytes()`.
  #[inline]
  #[must_use]
  pub const fn payload_hash64(&self) -> u64 {
    self.payload_hash64
  }

  /// Original unparsed exchange payload bytes.
  #[inline]
  #[must_use]
  pub fn raw_bytes(&self) -> &[u8] {
    &self.raw_bytes
  }
}

/// Canonical Silver-layer trade execution record.
///
/// Prices and sizes are preserved as exact decimal strings (never `f64`) to prevent floating-point
/// precision drift before Arrow `DECIMAL(38, 18)` or `karat` conversion.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TradeRecord {
  exchange_ts_ns: i64,
  recv_ts_ns: i64,
  symbol: String,
  trade_id: String,
  venue_seq: u64,
  side: Side,
  price: String,
  size: String,
  liquidation: bool,
  payload_hash64: u64,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl TradeRecord {
  /// Creates a new [`TradeRecord`].
  #[allow(clippy::too_many_arguments)] // Direct constructor for the Silver trades table columns.
  #[must_use]
  pub const fn new(
    exchange_ts_ns: i64,
    recv_ts_ns: i64,
    symbol: String,
    trade_id: String,
    venue_seq: u64,
    side: Side,
    price: String,
    size: String,
    liquidation: bool,
    payload_hash64: u64,
  ) -> Self {
    Self {
      exchange_ts_ns,
      recv_ts_ns,
      symbol,
      trade_id,
      venue_seq,
      side,
      price,
      size,
      liquidation,
      payload_hash64,
    }
  }

  /// Exchange execution timestamp in Unix nanoseconds.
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

  /// Venue instrument symbol.
  #[inline]
  #[must_use]
  pub fn symbol(&self) -> &str {
    &self.symbol
  }

  /// Venue-assigned trade identifier.
  #[inline]
  #[must_use]
  pub fn trade_id(&self) -> &str {
    &self.trade_id
  }

  /// Venue sequence number (`0` if unsequenced).
  #[inline]
  #[must_use]
  pub const fn venue_seq(&self) -> u64 {
    self.venue_seq
  }

  /// Taker aggression side.
  #[inline]
  #[must_use]
  pub const fn side(&self) -> Side {
    self.side
  }

  /// Exact decimal execution price string.
  #[inline]
  #[must_use]
  pub fn price(&self) -> &str {
    &self.price
  }

  /// Exact decimal execution size string.
  #[inline]
  #[must_use]
  pub fn size(&self) -> &str {
    &self.size
  }

  /// `true` when the trade originated from a liquidation match.
  #[inline]
  #[must_use]
  pub const fn is_liquidation(&self) -> bool {
    self.liquidation
  }

  /// 64-bit `xxh3` payload hash for deduplication.
  #[inline]
  #[must_use]
  pub const fn payload_hash64(&self) -> u64 {
    self.payload_hash64
  }
}

/// Single price-size level inside an L2 order-book snapshot.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PriceLevel {
  price: String,
  size: String,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl PriceLevel {
  /// Creates a new [`PriceLevel`] from exact decimal price and size strings.
  #[inline]
  #[must_use]
  pub const fn new(price: String, size: String) -> Self {
    Self { price, size }
  }

  /// Exact decimal price string.
  #[inline]
  #[must_use]
  pub fn price(&self) -> &str {
    &self.price
  }

  /// Exact decimal resting size string.
  #[inline]
  #[must_use]
  pub fn size(&self) -> &str {
    &self.size
  }
}

/// Canonical Silver-layer L2 order-book snapshot record.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct L2BookSnapshotRecord {
  exchange_ts_ns: i64,
  recv_ts_ns: i64,
  symbol: String,
  venue_seq: u64,
  epoch_id: u64,
  bids: Vec<PriceLevel>,
  asks: Vec<PriceLevel>,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl L2BookSnapshotRecord {
  /// Creates a new [`L2BookSnapshotRecord`].
  #[must_use]
  pub const fn new(
    exchange_ts_ns: i64,
    recv_ts_ns: i64,
    symbol: String,
    venue_seq: u64,
    epoch_id: u64,
    bids: Vec<PriceLevel>,
    asks: Vec<PriceLevel>,
  ) -> Self {
    Self {
      exchange_ts_ns,
      recv_ts_ns,
      symbol,
      venue_seq,
      epoch_id,
      bids,
      asks,
    }
  }

  /// Exchange snapshot timestamp in Unix nanoseconds.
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

  /// Venue instrument symbol.
  #[inline]
  #[must_use]
  pub fn symbol(&self) -> &str {
    &self.symbol
  }

  /// Exchange sequence number (`0` if unsequenced).
  #[inline]
  #[must_use]
  pub const fn venue_seq(&self) -> u64 {
    self.venue_seq
  }

  /// Connection or resync epoch identifier.
  #[inline]
  #[must_use]
  pub const fn epoch_id(&self) -> u64 {
    self.epoch_id
  }

  /// Bid levels ordered best-to-worst.
  #[inline]
  #[must_use]
  pub fn bids(&self) -> &[PriceLevel] {
    &self.bids
  }

  /// Ask levels ordered best-to-worst.
  #[inline]
  #[must_use]
  pub fn asks(&self) -> &[PriceLevel] {
    &self.asks
  }
}

/// Canonical Silver-layer incremental L2 order-book level update.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct L2BookDeltaRecord {
  exchange_ts_ns: i64,
  recv_ts_ns: i64,
  symbol: String,
  venue_seq: u64,
  epoch_id: u64,
  side: Side,
  price: String,
  new_size: String,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl L2BookDeltaRecord {
  /// Creates a new [`L2BookDeltaRecord`].
  #[allow(clippy::too_many_arguments)] // Direct constructor for the Silver L2 delta table columns.
  #[must_use]
  pub const fn new(
    exchange_ts_ns: i64,
    recv_ts_ns: i64,
    symbol: String,
    venue_seq: u64,
    epoch_id: u64,
    side: Side,
    price: String,
    new_size: String,
  ) -> Self {
    Self {
      exchange_ts_ns,
      recv_ts_ns,
      symbol,
      venue_seq,
      epoch_id,
      side,
      price,
      new_size,
    }
  }

  /// Exchange update timestamp in Unix nanoseconds.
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

  /// Venue instrument symbol.
  #[inline]
  #[must_use]
  pub fn symbol(&self) -> &str {
    &self.symbol
  }

  /// Exchange sequence number (`0` if unsequenced).
  #[inline]
  #[must_use]
  pub const fn venue_seq(&self) -> u64 {
    self.venue_seq
  }

  /// Active connection or resync epoch.
  #[inline]
  #[must_use]
  pub const fn epoch_id(&self) -> u64 {
    self.epoch_id
  }

  /// Book side modified by this delta.
  #[inline]
  #[must_use]
  pub const fn side(&self) -> Side {
    self.side
  }

  /// Exact decimal price level string.
  #[inline]
  #[must_use]
  pub fn price(&self) -> &str {
    &self.price
  }

  /// Exact decimal new aggregate size at `price()` (`"0"` removes the level).
  #[inline]
  #[must_use]
  pub fn new_size(&self) -> &str {
    &self.new_size
  }
}

/// Canonical Silver-layer funding rate, mark/index price, and open-interest record.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FundingOiRecord {
  exchange_ts_ns: i64,
  recv_ts_ns: i64,
  symbol: String,
  funding_rate: String,
  predicted_funding_rate: Option<String>,
  next_funding_ts_ns: Option<i64>,
  mark_price: String,
  index_price: Option<String>,
  mid_price: Option<String>,
  open_interest_base: Option<String>,
  open_interest_usd: Option<String>,
  volume_24h_usd: Option<String>,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl FundingOiRecord {
  /// Creates a new [`FundingOiRecord`].
  #[allow(clippy::too_many_arguments)] // Direct constructor for the Silver funding_and_oi table columns.
  #[must_use]
  pub const fn new(
    exchange_ts_ns: i64,
    recv_ts_ns: i64,
    symbol: String,
    funding_rate: String,
    predicted_funding_rate: Option<String>,
    next_funding_ts_ns: Option<i64>,
    mark_price: String,
    index_price: Option<String>,
    mid_price: Option<String>,
    open_interest_base: Option<String>,
    open_interest_usd: Option<String>,
    volume_24h_usd: Option<String>,
  ) -> Self {
    Self {
      exchange_ts_ns,
      recv_ts_ns,
      symbol,
      funding_rate,
      predicted_funding_rate,
      next_funding_ts_ns,
      mark_price,
      index_price,
      mid_price,
      open_interest_base,
      open_interest_usd,
      volume_24h_usd,
    }
  }

  /// Exchange timestamp in Unix nanoseconds.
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

  /// Venue instrument symbol.
  #[inline]
  #[must_use]
  pub fn symbol(&self) -> &str {
    &self.symbol
  }

  /// Current funding rate as an exact decimal string.
  #[inline]
  #[must_use]
  pub fn funding_rate(&self) -> &str {
    &self.funding_rate
  }

  /// Next predicted funding rate when provided by the venue.
  #[inline]
  #[must_use]
  pub fn predicted_funding_rate(&self) -> Option<&str> {
    self.predicted_funding_rate.as_deref()
  }

  /// Next funding settlement timestamp in Unix nanoseconds when provided.
  #[inline]
  #[must_use]
  pub const fn next_funding_ts_ns(&self) -> Option<i64> {
    self.next_funding_ts_ns
  }

  /// Exact decimal mark price string.
  #[inline]
  #[must_use]
  pub fn mark_price(&self) -> &str {
    &self.mark_price
  }

  /// Exact decimal oracle/index price string when provided.
  #[inline]
  #[must_use]
  pub fn index_price(&self) -> Option<&str> {
    self.index_price.as_deref()
  }

  /// Exact decimal mid price string when provided.
  #[inline]
  #[must_use]
  pub fn mid_price(&self) -> Option<&str> {
    self.mid_price.as_deref()
  }

  /// Open interest in base asset units when provided.
  #[inline]
  #[must_use]
  pub fn open_interest_base(&self) -> Option<&str> {
    self.open_interest_base.as_deref()
  }

  /// Open interest in USD notional when provided.
  #[inline]
  #[must_use]
  pub fn open_interest_usd(&self) -> Option<&str> {
    self.open_interest_usd.as_deref()
  }

  /// Rolling 24-hour volume in USD notional when provided.
  #[inline]
  #[must_use]
  pub fn volume_24h_usd(&self) -> Option<&str> {
    self.volume_24h_usd.as_deref()
  }
}

/// Canonical Silver-layer liquidation event record.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LiquidationRecord {
  exchange_ts_ns: i64,
  recv_ts_ns: i64,
  symbol: String,
  side: Side,
  price: String,
  size: String,
  order_type: Option<String>,
  payload_hash64: u64,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl LiquidationRecord {
  /// Creates a new [`LiquidationRecord`].
  #[allow(clippy::too_many_arguments)] // Direct constructor for the Silver liquidations table columns.
  #[must_use]
  pub const fn new(
    exchange_ts_ns: i64,
    recv_ts_ns: i64,
    symbol: String,
    side: Side,
    price: String,
    size: String,
    order_type: Option<String>,
    payload_hash64: u64,
  ) -> Self {
    Self {
      exchange_ts_ns,
      recv_ts_ns,
      symbol,
      side,
      price,
      size,
      order_type,
      payload_hash64,
    }
  }

  /// Exchange timestamp in Unix nanoseconds.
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

  /// Venue instrument symbol.
  #[inline]
  #[must_use]
  pub fn symbol(&self) -> &str {
    &self.symbol
  }

  /// Liquidated order side.
  #[inline]
  #[must_use]
  pub const fn side(&self) -> Side {
    self.side
  }

  /// Exact decimal liquidation price string.
  #[inline]
  #[must_use]
  pub fn price(&self) -> &str {
    &self.price
  }

  /// Exact decimal liquidated quantity string.
  #[inline]
  #[must_use]
  pub fn size(&self) -> &str {
    &self.size
  }

  /// Optional venue order type descriptor.
  #[inline]
  #[must_use]
  pub fn order_type(&self) -> Option<&str> {
    self.order_type.as_deref()
  }

  /// 64-bit `xxh3` payload digest for deduplication.
  #[inline]
  #[must_use]
  pub const fn payload_hash64(&self) -> u64 {
    self.payload_hash64
  }
}

/// Canonical Silver-layer instrument metadata snapshot.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct InstrumentRecord {
  snapshot_ts_ns: i64,
  symbol: String,
  base_asset: String,
  quote_asset: String,
  contract_type: String,
  tick_size: String,
  lot_size: String,
  max_leverage: Option<u32>,
  funding_interval_secs: Option<u32>,
  status: String,
  raw_meta_json: String,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl InstrumentRecord {
  /// Creates a new [`InstrumentRecord`].
  #[allow(clippy::too_many_arguments)] // Direct constructor for the Silver instruments table columns.
  #[must_use]
  pub const fn new(
    snapshot_ts_ns: i64,
    symbol: String,
    base_asset: String,
    quote_asset: String,
    contract_type: String,
    tick_size: String,
    lot_size: String,
    max_leverage: Option<u32>,
    funding_interval_secs: Option<u32>,
    status: String,
    raw_meta_json: String,
  ) -> Self {
    Self {
      snapshot_ts_ns,
      symbol,
      base_asset,
      quote_asset,
      contract_type,
      tick_size,
      lot_size,
      max_leverage,
      funding_interval_secs,
      status,
      raw_meta_json,
    }
  }

  /// Snapshot capture timestamp in Unix nanoseconds.
  #[inline]
  #[must_use]
  pub const fn snapshot_ts_ns(&self) -> i64 {
    self.snapshot_ts_ns
  }

  /// Venue instrument symbol.
  #[inline]
  #[must_use]
  pub fn symbol(&self) -> &str {
    &self.symbol
  }

  /// Base asset ticker.
  #[inline]
  #[must_use]
  pub fn base_asset(&self) -> &str {
    &self.base_asset
  }

  /// Quote or settlement asset ticker.
  #[inline]
  #[must_use]
  pub fn quote_asset(&self) -> &str {
    &self.quote_asset
  }

  /// Contract kind (e.g. `"perpetual"`, `"spot"`).
  #[inline]
  #[must_use]
  pub fn contract_type(&self) -> &str {
    &self.contract_type
  }

  /// Minimum price increment as an exact decimal string.
  #[inline]
  #[must_use]
  pub fn tick_size(&self) -> &str {
    &self.tick_size
  }

  /// Minimum size increment as an exact decimal string.
  #[inline]
  #[must_use]
  pub fn lot_size(&self) -> &str {
    &self.lot_size
  }

  /// Maximum allowed leverage when applicable.
  #[inline]
  #[must_use]
  pub const fn max_leverage(&self) -> Option<u32> {
    self.max_leverage
  }

  /// Funding interval in seconds when applicable.
  #[inline]
  #[must_use]
  pub const fn funding_interval_secs(&self) -> Option<u32> {
    self.funding_interval_secs
  }

  /// Lifecycle status (e.g. `"active"`, `"delisted"`).
  #[inline]
  #[must_use]
  pub fn status(&self) -> &str {
    &self.status
  }

  /// Raw venue metadata JSON preserved verbatim for forward compatibility.
  #[inline]
  #[must_use]
  pub fn raw_meta_json(&self) -> &str {
    &self.raw_meta_json
  }
}
