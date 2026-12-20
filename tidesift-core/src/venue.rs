use core::fmt;
use core::str::FromStr;

use thiserror::Error;

/// Compact wire identifier for trading venues indexed by TideSift and TideFlow.
///
/// IDs `1..=999` are assigned to perpetual/spot DEX venues; IDs `1001..` are reserved for
/// optional centralized exchanges configured in private/self-hosted deployments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[repr(u16)]
#[non_exhaustive]
pub enum VenueId {
  /// Hyperliquid Core.
  Hyperliquid = 1,
  /// Lighter.
  Lighter = 2,
  /// Extended (`x10`).
  Extended = 3,
  /// Variational.
  Variational = 4,
  /// Pacifica.
  Pacifica = 5,
  /// Ostium.
  Ostium = 6,
  /// Aster.
  Aster = 7,
  /// EdgeX.
  EdgeX = 8,
  /// GRVT.
  Grvt = 9,
  /// Nado.
  Nado = 10,
  /// Phoenix.
  Phoenix = 11,
  /// Binance (reserved optional CEX slot).
  Binance = 1001,
  /// Bybit (reserved optional CEX slot).
  Bybit = 1002,
  /// OKX (reserved optional CEX slot).
  Okx = 1003,
  /// Coinbase (reserved optional CEX slot).
  Coinbase = 1004,
}

impl VenueId {
  /// All 11 Tier-1 perpetual DEX venues supported by the `*curl` workspace family.
  pub const PERP_DEXES: [Self; 11] = [
    Self::Hyperliquid,
    Self::Lighter,
    Self::Extended,
    Self::Variational,
    Self::Pacifica,
    Self::Ostium,
    Self::Aster,
    Self::EdgeX,
    Self::Grvt,
    Self::Nado,
    Self::Phoenix,
  ];

  /// Returns the compact `u16` wire discriminant.
  #[inline]
  #[must_use]
  pub const fn as_u16(self) -> u16 {
    self as u16
  }

  /// Decodes a compact `u16` wire discriminant into a [`VenueId`].
  #[inline]
  pub const fn from_u16(value: u16) -> Result<Self, ParseVenueIdError> {
    match value {
      1 => Ok(Self::Hyperliquid),
      2 => Ok(Self::Lighter),
      3 => Ok(Self::Extended),
      4 => Ok(Self::Variational),
      5 => Ok(Self::Pacifica),
      6 => Ok(Self::Ostium),
      7 => Ok(Self::Aster),
      8 => Ok(Self::EdgeX),
      9 => Ok(Self::Grvt),
      10 => Ok(Self::Nado),
      11 => Ok(Self::Phoenix),
      1001 => Ok(Self::Binance),
      1002 => Ok(Self::Bybit),
      1003 => Ok(Self::Okx),
      1004 => Ok(Self::Coinbase),
      other => Err(ParseVenueIdError::UnknownId(other)),
    }
  }

  /// Returns the lowercase canonical slug used in object-storage partition paths and configs.
  #[inline]
  #[must_use]
  pub const fn slug(self) -> &'static str {
    match self {
      Self::Hyperliquid => "hyperliquid",
      Self::Lighter => "lighter",
      Self::Extended => "extended",
      Self::Variational => "variational",
      Self::Pacifica => "pacifica",
      Self::Ostium => "ostium",
      Self::Aster => "aster",
      Self::EdgeX => "edgex",
      Self::Grvt => "grvt",
      Self::Nado => "nado",
      Self::Phoenix => "phoenix",
      Self::Binance => "binance",
      Self::Bybit => "bybit",
      Self::Okx => "okx",
      Self::Coinbase => "coinbase",
    }
  }

  /// Returns `true` for venues in the DEX ID range (`1..=999`).
  #[inline]
  #[must_use]
  pub const fn is_perp_dex(self) -> bool {
    (self as u16) < 1000
  }
}

impl fmt::Display for VenueId {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.slug())
  }
}

impl TryFrom<u16> for VenueId {
  type Error = ParseVenueIdError;

  #[inline]
  fn try_from(value: u16) -> Result<Self, Self::Error> {
    Self::from_u16(value)
  }
}

impl From<VenueId> for u16 {
  #[inline]
  fn from(venue: VenueId) -> Self {
    venue.as_u16()
  }
}

impl FromStr for VenueId {
  type Err = ParseVenueIdError;

  fn from_str(s: &str) -> Result<Self, Self::Err> {
    match s {
      "hyperliquid" => Ok(Self::Hyperliquid),
      "lighter" => Ok(Self::Lighter),
      "extended" | "x10" => Ok(Self::Extended),
      "variational" => Ok(Self::Variational),
      "pacifica" => Ok(Self::Pacifica),
      "ostium" => Ok(Self::Ostium),
      "aster" => Ok(Self::Aster),
      "edgex" => Ok(Self::EdgeX),
      "grvt" => Ok(Self::Grvt),
      "nado" => Ok(Self::Nado),
      "phoenix" => Ok(Self::Phoenix),
      "binance" => Ok(Self::Binance),
      "bybit" => Ok(Self::Bybit),
      "okx" => Ok(Self::Okx),
      "coinbase" => Ok(Self::Coinbase),
      _ => Err(ParseVenueIdError::UnknownSlug),
    }
  }
}

/// Error returned when decoding a [`VenueId`] from a wire integer or canonical slug.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ParseVenueIdError {
  /// Wire `u16` value did not match any known venue.
  #[error("unknown venue wire id: {0}")]
  UnknownId(u16),
  /// String slug did not match any known venue.
  #[error("unknown venue slug")]
  UnknownSlug,
}

/// Storage tier in the R2/S3 dataset hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum StorageLayer {
  /// Bronze lossless raw exchange wire bytes (`layer=raw_wire`).
  RawWire,
  /// Silver normalized canonical tables (`layer=canonical`).
  Canonical,
}

impl StorageLayer {
  /// Returns the partition directory segment value (`"raw_wire"` or `"canonical"`).
  #[inline]
  #[must_use]
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::RawWire => "raw_wire",
      Self::Canonical => "canonical",
    }
  }
}

impl fmt::Display for StorageLayer {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.as_str())
  }
}

impl FromStr for StorageLayer {
  type Err = ParseStorageLayerError;

  fn from_str(s: &str) -> Result<Self, Self::Err> {
    match s {
      "raw_wire" => Ok(Self::RawWire),
      "canonical" => Ok(Self::Canonical),
      _ => Err(ParseStorageLayerError),
    }
  }
}

/// Error returned when parsing a [`StorageLayer`] from a string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("unknown storage layer")]
pub struct ParseStorageLayerError;

/// Logical dataset stream / table kind captured by TideSift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[repr(u16)]
#[non_exhaustive]
pub enum StreamKind {
  /// Lossless raw wire frames (Bronze).
  RawWire = 1,
  /// Normalized individual trade executions (`trades`).
  Trades = 2,
  /// Normalized L2 book snapshots (`l2_book_snapshots`).
  L2BookSnapshots = 3,
  /// Normalized incremental L2 book deltas (`l2_book_deltas`).
  L2BookDeltas = 4,
  /// Normalized funding rates, mark/index prices, and open interest (`funding_and_oi`).
  FundingAndOi = 5,
  /// Normalized liquidation events (`liquidations`).
  Liquidations = 6,
  /// Normalized instrument metadata snapshots (`instruments`).
  Instruments = 7,
}

impl StreamKind {
  /// Returns the compact `u16` wire identifier.
  #[inline]
  #[must_use]
  pub const fn as_u16(self) -> u16 {
    self as u16
  }

  /// Decodes a compact `u16` wire identifier into a [`StreamKind`].
  #[inline]
  pub const fn from_u16(value: u16) -> Result<Self, ParseStreamKindError> {
    match value {
      1 => Ok(Self::RawWire),
      2 => Ok(Self::Trades),
      3 => Ok(Self::L2BookSnapshots),
      4 => Ok(Self::L2BookDeltas),
      5 => Ok(Self::FundingAndOi),
      6 => Ok(Self::Liquidations),
      7 => Ok(Self::Instruments),
      other => Err(ParseStreamKindError::UnknownId(other)),
    }
  }

  /// Returns the canonical object-storage `table=...` segment name.
  #[inline]
  #[must_use]
  pub const fn table_name(self) -> &'static str {
    match self {
      Self::RawWire => "raw_wire",
      Self::Trades => "trades",
      Self::L2BookSnapshots => "l2_book_snapshots",
      Self::L2BookDeltas => "l2_book_deltas",
      Self::FundingAndOi => "funding_and_oi",
      Self::Liquidations => "liquidations",
      Self::Instruments => "instruments",
    }
  }

  /// Returns the default [`StorageLayer`] for this stream.
  #[inline]
  #[must_use]
  pub const fn default_layer(self) -> StorageLayer {
    match self {
      Self::RawWire => StorageLayer::RawWire,
      _ => StorageLayer::Canonical,
    }
  }
}

impl fmt::Display for StreamKind {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.table_name())
  }
}

impl TryFrom<u16> for StreamKind {
  type Error = ParseStreamKindError;

  #[inline]
  fn try_from(value: u16) -> Result<Self, Self::Error> {
    Self::from_u16(value)
  }
}

impl From<StreamKind> for u16 {
  #[inline]
  fn from(stream: StreamKind) -> Self {
    stream.as_u16()
  }
}

impl FromStr for StreamKind {
  type Err = ParseStreamKindError;

  fn from_str(s: &str) -> Result<Self, Self::Err> {
    match s {
      "raw_wire" => Ok(Self::RawWire),
      "trades" => Ok(Self::Trades),
      "l2_book_snapshots" => Ok(Self::L2BookSnapshots),
      "l2_book_deltas" => Ok(Self::L2BookDeltas),
      "funding_and_oi" => Ok(Self::FundingAndOi),
      "liquidations" => Ok(Self::Liquidations),
      "instruments" => Ok(Self::Instruments),
      _ => Err(ParseStreamKindError::UnknownTableName),
    }
  }
}

/// Error returned when decoding a [`StreamKind`] from a wire integer or table name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ParseStreamKindError {
  /// Wire `u16` value did not match any known stream.
  #[error("unknown stream wire id: {0}")]
  UnknownId(u16),
  /// Table name did not match any known stream.
  #[error("unknown stream table name")]
  UnknownTableName,
}
