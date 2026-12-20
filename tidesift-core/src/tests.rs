use core::str::FromStr;

use crate::{
  BookResync, DedupKey, EpochBoundary, FrameFlags, FrameHeader, FrameHeaderError, FrameKind,
  GapMarker, GapReason, HEADER_LEN, HourPartition, MarketOrder, ParseStorageLayerError,
  ParseStreamKindError, ParseVenueIdError, PartitionError, RawWireKind, SCHEMA_VERSION_V1, Side,
  StorageLayer, StreamKind, VenueId, payload_hash64,
};

#[test]
fn frame_header_encode_decode_roundtrip_and_offsets() {
  let payload = br#"{"channel":"trades","data":[{"coin":"BTC","px":"100000.5"}]}"#;
  let hash = payload_hash64(payload);
  let flags = FrameFlags::v1()
    .with_venue_seq(true)
    .with_raw_bytes(true)
    .with_compressed(false);

  let header = FrameHeader::new(
    payload.len() as u32,
    FrameKind::RawWire,
    flags,
    VenueId::Hyperliquid.as_u16(),
    StreamKind::RawWire.as_u16(),
    42,
    9_001,
    1_766_200_000_123_456_789,
    1_766_200_000_124_000_000,
    77_777,
    hash,
    3,
  );

  let bytes = header.to_bytes();
  assert_eq!(bytes.len(), HEADER_LEN);
  assert_eq!(
    u32::from_le_bytes(bytes[0..4].try_into().unwrap()),
    payload.len() as u32
  );
  assert_eq!(
    u16::from_le_bytes(bytes[4..6].try_into().unwrap()),
    FrameKind::RawWire.as_u16()
  );
  assert_eq!(
    u16::from_le_bytes(bytes[6..8].try_into().unwrap()),
    flags.bits()
  );
  assert_eq!(u16::from_le_bytes(bytes[8..10].try_into().unwrap()), 1);
  assert_eq!(u16::from_le_bytes(bytes[10..12].try_into().unwrap()), 1);
  assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 42);
  assert_eq!(u64::from_le_bytes(bytes[16..24].try_into().unwrap()), 9_001);
  assert_eq!(
    i64::from_le_bytes(bytes[24..32].try_into().unwrap()),
    1_766_200_000_123_456_789
  );
  assert_eq!(
    i64::from_le_bytes(bytes[32..40].try_into().unwrap()),
    1_766_200_000_124_000_000
  );
  assert_eq!(
    u64::from_le_bytes(bytes[40..48].try_into().unwrap()),
    77_777
  );
  assert_eq!(u64::from_le_bytes(bytes[48..56].try_into().unwrap()), hash);
  assert_eq!(u64::from_le_bytes(bytes[56..64].try_into().unwrap()), 3);

  let decoded = FrameHeader::decode(&bytes).expect("valid 64-byte header must decode");
  assert_eq!(decoded, header);
  assert_eq!(decoded.payload_len(), payload.len() as u32);
  assert_eq!(decoded.kind(), FrameKind::RawWire);
  assert!(decoded.flags().has_venue_seq());
  assert!(decoded.flags().is_raw_bytes());
  assert!(!decoded.flags().is_compressed());
  assert_eq!(decoded.flags().schema_version(), SCHEMA_VERSION_V1);
  assert_eq!(decoded.venue_id(), 1);
  assert_eq!(decoded.channel_id(), 1);
  assert_eq!(decoded.instrument_id(), 42);
  assert_eq!(decoded.feed_seq(), 9_001);
  assert_eq!(decoded.exchange_ts_ns(), 1_766_200_000_123_456_789);
  assert_eq!(decoded.recv_ts_ns(), 1_766_200_000_124_000_000);
  assert_eq!(decoded.venue_seq(), 77_777);
  assert_eq!(decoded.payload_hash64(), hash);
  assert_eq!(decoded.epoch_id(), 3);
}

#[test]
fn frame_header_rejects_short_buffer_and_unknown_kind() {
  let short = [0u8; 63];
  assert_eq!(
    FrameHeader::decode(&short),
    Err(FrameHeaderError::BufferTooShort { actual: 63 })
  );

  let mut bad = [0u8; HEADER_LEN];
  bad[4..6].copy_from_slice(&999u16.to_le_bytes());
  assert_eq!(
    FrameHeader::decode(&bad),
    Err(FrameHeaderError::UnknownFrameKind(999))
  );
}

#[test]
fn frame_kind_and_flags_roundtrip() {
  let kinds = [
    FrameKind::RawWire,
    FrameKind::Trade,
    FrameKind::L2Snapshot,
    FrameKind::L2Delta,
    FrameKind::FundingOi,
    FrameKind::Liquidation,
    FrameKind::Instrument,
    FrameKind::Heartbeat,
    FrameKind::GapMarker,
    FrameKind::ResetEpoch,
  ];
  for kind in kinds {
    let raw: u16 = kind.into();
    assert_eq!(FrameKind::try_from(raw), Ok(kind));
  }
  assert_eq!(
    FrameKind::try_from(0u16),
    Err(FrameHeaderError::UnknownFrameKind(0))
  );

  let flags = FrameFlags::empty()
    .with_venue_seq(true)
    .with_raw_bytes(false)
    .with_compressed(true)
    .with_schema_version(42);
  assert!(flags.has_venue_seq());
  assert!(!flags.is_raw_bytes());
  assert!(flags.is_compressed());
  assert_eq!(flags.schema_version(), 42);
  assert_eq!(FrameFlags::from_bits(flags.bits()), flags);

  let cleared = flags
    .with_venue_seq(false)
    .with_compressed(false)
    .with_raw_bytes(true);
  assert!(!cleared.has_venue_seq());
  assert!(!cleared.is_compressed());
  assert!(cleared.is_raw_bytes());
  assert_eq!(cleared.schema_version(), 42);
}

#[test]
fn venue_stream_and_layer_roundtrips() {
  assert_eq!(VenueId::PERP_DEXES.len(), 11);
  for venue in VenueId::PERP_DEXES {
    assert!(venue.is_perp_dex());
    let raw: u16 = venue.into();
    assert_eq!(VenueId::try_from(raw), Ok(venue));
    assert_eq!(VenueId::from_str(venue.slug()), Ok(venue));
    assert_eq!(std::format!("{venue}"), venue.slug());
  }
  assert_eq!(VenueId::from_str("x10"), Ok(VenueId::Extended));
  for cex in [
    VenueId::Binance,
    VenueId::Bybit,
    VenueId::Okx,
    VenueId::Coinbase,
  ] {
    assert!(!cex.is_perp_dex());
    assert_eq!(VenueId::try_from(cex.as_u16()), Ok(cex));
    assert_eq!(VenueId::from_str(cex.slug()), Ok(cex));
  }
  assert_eq!(
    VenueId::try_from(0u16),
    Err(ParseVenueIdError::UnknownId(0))
  );
  assert_eq!(
    VenueId::from_str("unknown"),
    Err(ParseVenueIdError::UnknownSlug)
  );

  let streams = [
    StreamKind::RawWire,
    StreamKind::Trades,
    StreamKind::L2BookSnapshots,
    StreamKind::L2BookDeltas,
    StreamKind::FundingAndOi,
    StreamKind::Liquidations,
    StreamKind::Instruments,
  ];
  for stream in streams {
    let raw: u16 = stream.into();
    assert_eq!(StreamKind::try_from(raw), Ok(stream));
    assert_eq!(StreamKind::from_str(stream.table_name()), Ok(stream));
    assert_eq!(std::format!("{stream}"), stream.table_name());
  }
  assert_eq!(StreamKind::RawWire.default_layer(), StorageLayer::RawWire);
  assert_eq!(StreamKind::Trades.default_layer(), StorageLayer::Canonical);
  assert_eq!(
    StreamKind::try_from(99u16),
    Err(ParseStreamKindError::UnknownId(99))
  );
  assert_eq!(
    StreamKind::from_str("foo"),
    Err(ParseStreamKindError::UnknownTableName)
  );

  assert_eq!(
    StorageLayer::from_str("raw_wire"),
    Ok(StorageLayer::RawWire)
  );
  assert_eq!(
    StorageLayer::from_str("canonical"),
    Ok(StorageLayer::Canonical)
  );
  assert_eq!(StorageLayer::from_str("other"), Err(ParseStorageLayerError));
  assert_eq!(std::format!("{}", StorageLayer::RawWire), "raw_wire");
  assert_eq!(std::format!("{}", StorageLayer::Canonical), "canonical");
}

#[test]
fn lifecycle_ordering_and_markers() {
  let a = MarketOrder::new(100, 1, 5);
  let b = MarketOrder::new(100, 2, 1);
  let c = MarketOrder::new(101, 0, 0);
  assert!(a < b);
  assert!(b < c);
  assert_eq!(a.exchange_ts_ns(), 100);
  assert_eq!(a.venue_seq(), 1);
  assert_eq!(a.feed_seq(), 5);

  let k1 = DedupKey::VenueSeq { venue_seq: 10 };
  let k2 = DedupKey::TsHash {
    exchange_ts_ns: 100,
    payload_hash64: payload_hash64(b"frame-a"),
  };
  let k3 = DedupKey::PollSnapshot {
    snapshot_ts_ns: 200,
  };
  assert_ne!(k1, k2);
  assert_ne!(k2, k3);

  let gap = GapMarker::new(
    VenueId::Hyperliquid,
    StreamKind::L2BookDeltas,
    2,
    1_000,
    2_000,
    5,
    GapReason::WsDisconnected,
  );
  assert_eq!(gap.venue(), VenueId::Hyperliquid);
  assert_eq!(gap.stream(), StreamKind::L2BookDeltas);
  assert_eq!(gap.epoch_id(), 2);
  assert_eq!(gap.from_ts_ns(), 1_000);
  assert_eq!(gap.to_ts_ns(), 2_000);
  assert_eq!(gap.dropped_frames(), 5);
  assert_eq!(gap.reason(), GapReason::WsDisconnected);

  let epoch = EpochBoundary::new(VenueId::Lighter, 1, 2, 3_000);
  assert_eq!(epoch.venue(), VenueId::Lighter);
  assert_eq!(epoch.previous_epoch_id(), 1);
  assert_eq!(epoch.new_epoch_id(), 2);
  assert_eq!(epoch.recv_ts_ns(), 3_000);

  let resync = BookResync::new(VenueId::Hyperliquid, 7, 2, 88, 4_000);
  assert_eq!(resync.venue(), VenueId::Hyperliquid);
  assert_eq!(resync.instrument_id(), 7);
  assert_eq!(resync.epoch_id(), 2);
  assert_eq!(resync.snapshot_venue_seq(), 88);
  assert_eq!(resync.recv_ts_ns(), 4_000);

  assert_eq!(Side::Bid.as_u8(), 0);
  assert_eq!(Side::Ask.as_u8(), 1);
  assert_eq!(Side::Bid.as_str(), "bid");
  assert_eq!(Side::Ask.as_str(), "ask");
  assert_eq!(RawWireKind::WsMessage.as_u8(), 1);
  assert_eq!(RawWireKind::ResetEpoch.as_u8(), 5);
}

#[test]
fn hour_partition_validation_and_unix_conversion() {
  // 1970-01-01T00:00:00Z
  let epoch = HourPartition::from_unix_ns(0).expect("unix epoch is valid");
  assert_eq!(epoch, HourPartition::new(1970, 1, 1, 0).unwrap());
  assert_eq!(std::format!("{epoch}"), "1970-01-01T00Z");

  // 2024-02-29T23:59:59Z (leap day): 1709251199 seconds
  let leap = HourPartition::from_unix_ns(1_709_251_199_i64 * 1_000_000_000).unwrap();
  assert_eq!(leap.year(), 2024);
  assert_eq!(leap.month(), 2);
  assert_eq!(leap.day(), 29);
  assert_eq!(leap.hour(), 23);

  // Non-leap 2025-02-29 rejected; leap 2000-02-29 accepted; non-leap 2100-02-29 rejected
  assert!(HourPartition::new(2000, 2, 29, 0).is_ok());
  assert_eq!(
    HourPartition::new(2025, 2, 29, 0),
    Err(PartitionError::InvalidDay {
      year: 2025,
      month: 2,
      day: 29,
    })
  );
  assert_eq!(
    HourPartition::new(2100, 2, 29, 0),
    Err(PartitionError::InvalidDay {
      year: 2100,
      month: 2,
      day: 29,
    })
  );
  assert_eq!(
    HourPartition::new(1969, 12, 31, 23),
    Err(PartitionError::InvalidYear(1969))
  );
  assert_eq!(
    HourPartition::new(2026, 0, 1, 0),
    Err(PartitionError::InvalidMonth(0))
  );
  assert_eq!(
    HourPartition::new(2026, 13, 1, 0),
    Err(PartitionError::InvalidMonth(13))
  );
  assert_eq!(
    HourPartition::new(2026, 12, 20, 24),
    Err(PartitionError::InvalidHour(24))
  );
  assert_eq!(
    HourPartition::from_unix_ns(-1),
    Err(PartitionError::TimestampOutOfRange(-1))
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn canonical_records_paths_and_manifest() {
  use crate::{
    FundingOiRecord, GapRecord, HourManifest, InstrumentRecord, L2BookDeltaRecord,
    L2BookSnapshotRecord, LiquidationRecord, PriceLevel, RawWireRecord, TradeRecord, manifest_path,
    published_part_path, raw_part_path,
  };

  let part = HourPartition::new(2026, 12, 20, 4).unwrap();
  assert_eq!(
    raw_part_path(
      StorageLayer::RawWire,
      StreamKind::RawWire,
      VenueId::Hyperliquid,
      part,
      100,
      200,
      "arch-tokyo-a",
      7,
    ),
    "v1/raw_parts/layer=raw_wire/table=raw_wire/venue=hyperliquid/dt=2026-12-20/hr=04/part-100-200-arch-tokyo-a-7.parquet"
  );
  assert_eq!(
    published_part_path(
      StorageLayer::Canonical,
      StreamKind::Trades,
      VenueId::Hyperliquid,
      part,
    ),
    "v1/published/layer=canonical/table=trades/venue=hyperliquid/dt=2026-12-20/part-04.parquet"
  );
  assert_eq!(
    manifest_path(
      StorageLayer::Canonical,
      StreamKind::Trades,
      VenueId::Hyperliquid,
      part,
    ),
    "v1/published/layer=canonical/table=trades/venue=hyperliquid/dt=2026-12-20/_manifest-04.json"
  );

  let raw = RawWireRecord::new(
    200,
    190,
    0,
    1,
    "trades".into(),
    Some("BTC".into()),
    RawWireKind::WsMessage,
    b"{\"px\":\"100\"}".to_vec(),
  );
  assert_eq!(raw.payload_hash64(), payload_hash64(raw.raw_bytes()));
  assert_eq!(raw.channel(), "trades");
  assert_eq!(raw.symbol(), Some("BTC"));
  assert_eq!(raw.recv_ts_ns(), 200);
  assert_eq!(raw.exchange_ts_ns(), 190);
  assert_eq!(raw.venue_seq(), 0);
  assert_eq!(raw.epoch_id(), 1);
  assert_eq!(raw.kind(), RawWireKind::WsMessage);

  let trade = TradeRecord::new(
    190,
    200,
    "BTC".into(),
    "t-1".into(),
    0,
    Side::Bid,
    "100000.5".into(),
    "0.25".into(),
    false,
    raw.payload_hash64(),
  );
  assert_eq!(trade.symbol(), "BTC");
  assert_eq!(trade.trade_id(), "t-1");
  assert_eq!(trade.price(), "100000.5");
  assert_eq!(trade.size(), "0.25");
  assert_eq!(trade.side(), Side::Bid);
  assert!(!trade.is_liquidation());
  assert_eq!(trade.exchange_ts_ns(), 190);
  assert_eq!(trade.recv_ts_ns(), 200);
  assert_eq!(trade.venue_seq(), 0);
  assert_eq!(trade.payload_hash64(), raw.payload_hash64());

  let snap = L2BookSnapshotRecord::new(
    190,
    200,
    "ETH".into(),
    11,
    1,
    std::vec![PriceLevel::new("3500.0".into(), "12.5".into())],
    std::vec![PriceLevel::new("3500.5".into(), "8.0".into())],
  );
  assert_eq!(snap.symbol(), "ETH");
  assert_eq!(snap.bids()[0].price(), "3500.0");
  assert_eq!(snap.bids()[0].size(), "12.5");
  assert_eq!(snap.asks()[0].price(), "3500.5");
  assert_eq!(snap.asks()[0].size(), "8.0");
  assert_eq!(snap.exchange_ts_ns(), 190);
  assert_eq!(snap.recv_ts_ns(), 200);
  assert_eq!(snap.venue_seq(), 11);
  assert_eq!(snap.epoch_id(), 1);

  let delta = L2BookDeltaRecord::new(
    191,
    201,
    "ETH".into(),
    12,
    1,
    Side::Ask,
    "3500.5".into(),
    "0".into(),
  );
  assert_eq!(delta.symbol(), "ETH");
  assert_eq!(delta.side(), Side::Ask);
  assert_eq!(delta.price(), "3500.5");
  assert_eq!(delta.new_size(), "0");
  assert_eq!(delta.exchange_ts_ns(), 191);
  assert_eq!(delta.recv_ts_ns(), 201);
  assert_eq!(delta.venue_seq(), 12);
  assert_eq!(delta.epoch_id(), 1);

  let funding = FundingOiRecord::new(
    192,
    202,
    "BTC".into(),
    "0.0000125".into(),
    Some("0.0000150".into()),
    Some(300),
    "100000.0".into(),
    Some("99995.0".into()),
    Some("100000.25".into()),
    Some("1234.5".into()),
    Some("123450000.0".into()),
    Some("987654321.0".into()),
  );
  assert_eq!(funding.symbol(), "BTC");
  assert_eq!(funding.funding_rate(), "0.0000125");
  assert_eq!(funding.predicted_funding_rate(), Some("0.0000150"));
  assert_eq!(funding.next_funding_ts_ns(), Some(300));
  assert_eq!(funding.mark_price(), "100000.0");
  assert_eq!(funding.index_price(), Some("99995.0"));
  assert_eq!(funding.mid_price(), Some("100000.25"));
  assert_eq!(funding.open_interest_base(), Some("1234.5"));
  assert_eq!(funding.open_interest_usd(), Some("123450000.0"));
  assert_eq!(funding.volume_24h_usd(), Some("987654321.0"));
  assert_eq!(funding.exchange_ts_ns(), 192);
  assert_eq!(funding.recv_ts_ns(), 202);

  let liq = LiquidationRecord::new(
    193,
    203,
    "SOL".into(),
    Side::Ask,
    "220.5".into(),
    "50.0".into(),
    Some("market".into()),
    999,
  );
  assert_eq!(liq.symbol(), "SOL");
  assert_eq!(liq.side(), Side::Ask);
  assert_eq!(liq.price(), "220.5");
  assert_eq!(liq.size(), "50.0");
  assert_eq!(liq.order_type(), Some("market"));
  assert_eq!(liq.payload_hash64(), 999);
  assert_eq!(liq.exchange_ts_ns(), 193);
  assert_eq!(liq.recv_ts_ns(), 203);

  let inst = InstrumentRecord::new(
    194,
    "BTC".into(),
    "BTC".into(),
    "USDC".into(),
    "perpetual".into(),
    "0.5".into(),
    "0.001".into(),
    Some(50),
    Some(3600),
    "active".into(),
    "{}".into(),
  );
  assert_eq!(inst.snapshot_ts_ns(), 194);
  assert_eq!(inst.symbol(), "BTC");
  assert_eq!(inst.base_asset(), "BTC");
  assert_eq!(inst.quote_asset(), "USDC");
  assert_eq!(inst.contract_type(), "perpetual");
  assert_eq!(inst.tick_size(), "0.5");
  assert_eq!(inst.lot_size(), "0.001");
  assert_eq!(inst.max_leverage(), Some(50));
  assert_eq!(inst.funding_interval_secs(), Some(3600));
  assert_eq!(inst.status(), "active");
  assert_eq!(inst.raw_meta_json(), "{}");

  let gap_rec = GapRecord::new(100, 150, GapReason::WsDisconnected);
  assert_eq!(gap_rec.from_ts_ns(), 100);
  assert_eq!(gap_rec.to_ts_ns(), 150);
  assert_eq!(gap_rec.reason(), GapReason::WsDisconnected);

  let manifest = HourManifest::new(
    SCHEMA_VERSION_V1,
    StorageLayer::Canonical,
    VenueId::Hyperliquid,
    StreamKind::Trades,
    part,
    1_000,
    42,
    Some(100),
    Some(200),
    99.95,
    std::vec![gap_rec],
    std::vec![1, 2],
    "abcdef0123456789".into(),
    999_999,
  );
  assert_eq!(manifest.schema_version(), SCHEMA_VERSION_V1);
  assert_eq!(manifest.layer(), StorageLayer::Canonical);
  assert_eq!(manifest.venue(), VenueId::Hyperliquid);
  assert_eq!(manifest.stream(), StreamKind::Trades);
  assert_eq!(manifest.partition(), part);
  assert_eq!(manifest.row_count(), 1_000);
  assert_eq!(manifest.deduped_rows(), 42);
  assert_eq!(manifest.first_exchange_ts_ns(), Some(100));
  assert_eq!(manifest.last_exchange_ts_ns(), Some(200));
  assert!((manifest.coverage_pct() - 99.95).abs() < f64::EPSILON);
  assert_eq!(manifest.gap_events().len(), 1);
  assert_eq!(manifest.reset_epochs(), &[1, 2]);
  assert_eq!(manifest.sha256(), "abcdef0123456789");
  assert_eq!(manifest.compacted_at_ns(), 999_999);
}

#[cfg(feature = "serde")]
#[test]
fn serde_core_types_roundtrip() {
  let header = FrameHeader::new(
    128,
    FrameKind::Trade,
    FrameFlags::v1().with_venue_seq(true),
    VenueId::Hyperliquid.as_u16(),
    StreamKind::Trades.as_u16(),
    9,
    42,
    1_000,
    1_005,
    77,
    payload_hash64(b"trade"),
    1,
  );
  let json = serde_json::to_string(&header).expect("header serializes");
  let decoded: FrameHeader = serde_json::from_str(&json).expect("header deserializes");
  assert_eq!(decoded, header);

  let key = DedupKey::TsHash {
    exchange_ts_ns: 1_000,
    payload_hash64: payload_hash64(b"trade"),
  };
  let key_json = serde_json::to_string(&key).expect("dedup key serializes");
  let key_dec: DedupKey = serde_json::from_str(&key_json).expect("dedup key deserializes");
  assert_eq!(key_dec, key);
}

#[cfg(all(feature = "serde", any(feature = "std", feature = "alloc")))]
#[test]
fn serde_json_roundtrip() {
  use crate::{GapRecord, HourManifest};

  let part = HourPartition::new(2026, 12, 20, 4).unwrap();
  let manifest = HourManifest::new(
    SCHEMA_VERSION_V1,
    StorageLayer::RawWire,
    VenueId::Hyperliquid,
    StreamKind::RawWire,
    part,
    500,
    3,
    Some(1_000),
    Some(2_000),
    100.0,
    std::vec![GapRecord::new(1_200, 1_300, GapReason::SequenceJump)],
    std::vec![1],
    "00112233".into(),
    3_000,
  );
  let json = serde_json::to_string(&manifest).expect("manifest serializes");
  let decoded: HourManifest = serde_json::from_str(&json).expect("manifest deserializes");
  assert_eq!(decoded, manifest);
}
