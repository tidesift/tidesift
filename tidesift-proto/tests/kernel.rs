//! Public API integration tests covering dual-model (`Record` + `Columnar`) structs,
//! multi-venue `CompositeSource`, const durable identifiers, `cower` policies, `async`, and
//! `serde` feature tiers.

use std::collections::VecDeque;

use tidesift_proto::{
  Checkpoint, ClonePolicy, ColumnBatch, ColumnDef, ColumnName, ColumnReader, ColumnType,
  ColumnWriter, Columnar, CompositeSource, ContinuityEvent, DecimalSpec, EventEnvelope, FieldName,
  GapInfo, GapReason, IdCow, Identifiable, MarketSource, NextItem, PipelineName, Record,
  RecordSchema, SourceItem, TableName, Timestamp, Timestamped, VenueBranch, cower, dialect,
  time::civil,
};

const TRADE_TABLE: TableName = TableName::new("trades");
const COL_ID: ColumnName = ColumnName::new("trade_id");
const COL_EXCHANGE_TS: ColumnName = ColumnName::new("exchange_ts_ns");
const COL_PRICE: ColumnName = ColumnName::new("price");
const COL_SIZE: ColumnName = ColumnName::new("size");
const PRICE_SPEC: DecimalSpec = DecimalSpec::new(38, 18);

const TRADE_COLUMNS: &[ColumnDef] = &[
  ColumnDef::new(COL_ID, ColumnType::U64),
  ColumnDef::new(COL_EXCHANGE_TS, ColumnType::Timestamp),
  ColumnDef::new(COL_PRICE, ColumnType::Decimal(PRICE_SPEC)),
  ColumnDef::new(COL_SIZE, ColumnType::Decimal(PRICE_SPEC)),
];

/// Dual-model business struct implementing both OLTP `Record` and OLAP `Columnar`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Trade {
  trade_id: u64,
  exchange_ts: Timestamp,
  price_mantissa: i128,
  size_mantissa: i128,
}

impl Identifiable for Trade {
  type Id = u64;
  type IdBorrow = u64;
  type IdPolicy = ClonePolicy;

  fn id(&self) -> &Self::Id {
    &self.trade_id
  }
}

impl Timestamped for Trade {
  fn event_time(&self) -> Timestamp {
    self.exchange_ts
  }
}

impl Record for Trade {
  const TABLE: TableName = TRADE_TABLE;

  fn schema() -> RecordSchema {
    RecordSchema::new(TRADE_TABLE, TRADE_COLUMNS)
  }

  fn write_columns<W: ColumnWriter>(&self, writer: &mut W) -> Result<(), W::Error> {
    writer.write_u64(&COL_ID, self.trade_id)?;
    writer.write_timestamp(&COL_EXCHANGE_TS, self.exchange_ts)?;
    writer.write_decimal(&COL_PRICE, self.price_mantissa, PRICE_SPEC)?;
    writer.write_decimal(&COL_SIZE, self.size_mantissa, PRICE_SPEC)?;
    Ok(())
  }

  fn read_columns<R: ColumnReader>(reader: &mut R) -> Result<Self, R::Error> {
    Ok(Self {
      trade_id: reader.read_u64(&COL_ID)?,
      exchange_ts: reader.read_timestamp(&COL_EXCHANGE_TS)?,
      price_mantissa: reader.read_decimal(&COL_PRICE, PRICE_SPEC)?,
      size_mantissa: reader.read_decimal(&COL_SIZE, PRICE_SPEC)?,
    })
  }
}

impl Columnar for Trade {
  const TABLE: TableName = <Self as Record>::TABLE;

  fn schema() -> RecordSchema {
    <Self as Record>::schema()
  }

  fn write_columns<W: ColumnWriter>(&self, writer: &mut W) -> Result<(), W::Error> {
    <Self as Record>::write_columns(self, writer)
  }

  fn read_columns<R: ColumnReader>(reader: &mut R) -> Result<Self, R::Error> {
    <Self as Record>::read_columns(reader)
  }
}

/// Structure-of-Arrays columnar batch for `Trade`.
#[derive(Default)]
struct TradeBatch {
  trade_ids: Vec<u64>,
  exchange_timestamps: Vec<Timestamp>,
  prices: Vec<i128>,
  sizes: Vec<i128>,
}

impl ColumnBatch for TradeBatch {
  type Row = Trade;
  type Error = core::convert::Infallible;

  fn len(&self) -> usize {
    self.trade_ids.len()
  }

  fn push(&mut self, row: Self::Row) -> Result<(), Self::Error> {
    self.trade_ids.push(row.trade_id);
    self.exchange_timestamps.push(row.exchange_ts);
    self.prices.push(row.price_mantissa);
    self.sizes.push(row.size_mantissa);
    Ok(())
  }

  fn clear(&mut self) {
    self.trade_ids.clear();
    self.exchange_timestamps.clear();
    self.prices.clear();
    self.sizes.clear();
  }

  fn write_row<W: ColumnWriter>(&self, index: usize, writer: &mut W) -> Result<bool, W::Error> {
    if index >= self.len() {
      return Ok(false);
    }
    writer.write_u64(&COL_ID, self.trade_ids[index])?;
    writer.write_timestamp(&COL_EXCHANGE_TS, self.exchange_timestamps[index])?;
    writer.write_decimal(&COL_PRICE, self.prices[index], PRICE_SPEC)?;
    writer.write_decimal(&COL_SIZE, self.sizes[index], PRICE_SPEC)?;
    Ok(true)
  }
}

#[derive(Default)]
struct TradeRowWriter {
  trade_id: Option<u64>,
  exchange_ts: Option<Timestamp>,
  price: Option<i128>,
  size: Option<i128>,
}

struct TradeRowReader {
  trade_id: Option<u64>,
  exchange_ts: Option<Timestamp>,
  price: Option<i128>,
  size: Option<i128>,
}

impl ColumnWriter for TradeRowWriter {
  type Dialect = dialect::DuckDb;
  type Output = TradeRowReader;
  type Error = &'static str;

  fn invalid_value(_: &ColumnName, reason: &'static str) -> Self::Error {
    reason
  }
  fn write_null(&mut self, _: &ColumnName) -> Result<(), Self::Error> {
    Err("unexpected null")
  }
  fn write_bool(&mut self, _: &ColumnName, _: bool) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_i8(&mut self, _: &ColumnName, _: i8) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_i16(&mut self, _: &ColumnName, _: i16) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_i32(&mut self, _: &ColumnName, _: i32) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_i64(&mut self, _: &ColumnName, _: i64) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_i128(&mut self, _: &ColumnName, _: i128) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_u8(&mut self, _: &ColumnName, _: u8) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_u16(&mut self, _: &ColumnName, _: u16) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_u32(&mut self, _: &ColumnName, _: u32) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_u64(&mut self, name: &ColumnName, value: u64) -> Result<(), Self::Error> {
    if name == "trade_id" {
      self.trade_id = Some(value);
      Ok(())
    } else {
      Err("unknown u64 column")
    }
  }
  fn write_u128(&mut self, _: &ColumnName, _: u128) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_f32(&mut self, _: &ColumnName, _: f32) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_f64(&mut self, _: &ColumnName, _: f64) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_str(&mut self, _: &ColumnName, _: &str) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_bytes(&mut self, _: &ColumnName, _: &[u8]) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_timestamp(&mut self, name: &ColumnName, value: Timestamp) -> Result<(), Self::Error> {
    if name == "exchange_ts_ns" {
      self.exchange_ts = Some(value);
      Ok(())
    } else {
      Err("unknown timestamp column")
    }
  }
  fn write_date(&mut self, _: &ColumnName, _: civil::Date) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_datetime(&mut self, _: &ColumnName, _: civil::DateTime) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_decimal(
    &mut self,
    name: &ColumnName,
    mantissa: i128,
    spec: DecimalSpec,
  ) -> Result<(), Self::Error> {
    if spec != PRICE_SPEC {
      return Err("decimal spec mismatch");
    }
    match name.as_str() {
      "price" => {
        self.price = Some(mantissa);
        Ok(())
      }
      "size" => {
        self.size = Some(mantissa);
        Ok(())
      }
      _ => Err("unknown decimal column"),
    }
  }
  fn finish(self) -> Result<Self::Output, Self::Error> {
    if self.trade_id.is_some()
      && self.exchange_ts.is_some()
      && self.price.is_some()
      && self.size.is_some()
    {
      Ok(TradeRowReader {
        trade_id: self.trade_id,
        exchange_ts: self.exchange_ts,
        price: self.price,
        size: self.size,
      })
    } else {
      Err("incomplete trade row")
    }
  }
}

impl ColumnReader for TradeRowReader {
  type Dialect = dialect::DuckDb;
  type Error = &'static str;

  fn invalid_value(_: &ColumnName, reason: &'static str) -> Self::Error {
    reason
  }
  fn read_is_null(&mut self, _: &ColumnName) -> Result<bool, Self::Error> {
    Ok(false)
  }
  fn read_bool(&mut self, _: &ColumnName) -> Result<bool, Self::Error> {
    Err("unsupported")
  }
  fn read_i8(&mut self, _: &ColumnName) -> Result<i8, Self::Error> {
    Err("unsupported")
  }
  fn read_i16(&mut self, _: &ColumnName) -> Result<i16, Self::Error> {
    Err("unsupported")
  }
  fn read_i32(&mut self, _: &ColumnName) -> Result<i32, Self::Error> {
    Err("unsupported")
  }
  fn read_i64(&mut self, _: &ColumnName) -> Result<i64, Self::Error> {
    Err("unsupported")
  }
  fn read_i128(&mut self, _: &ColumnName) -> Result<i128, Self::Error> {
    Err("unsupported")
  }
  fn read_u8(&mut self, _: &ColumnName) -> Result<u8, Self::Error> {
    Err("unsupported")
  }
  fn read_u16(&mut self, _: &ColumnName) -> Result<u16, Self::Error> {
    Err("unsupported")
  }
  fn read_u32(&mut self, _: &ColumnName) -> Result<u32, Self::Error> {
    Err("unsupported")
  }
  fn read_u64(&mut self, name: &ColumnName) -> Result<u64, Self::Error> {
    if name == "trade_id" {
      self.trade_id.take().ok_or("missing trade_id")
    } else {
      Err("unknown u64 column")
    }
  }
  fn read_u128(&mut self, _: &ColumnName) -> Result<u128, Self::Error> {
    Err("unsupported")
  }
  fn read_f32(&mut self, _: &ColumnName) -> Result<f32, Self::Error> {
    Err("unsupported")
  }
  fn read_f64(&mut self, _: &ColumnName) -> Result<f64, Self::Error> {
    Err("unsupported")
  }
  fn read_str<T, F>(&mut self, _: &ColumnName, _: F) -> Result<T, Self::Error>
  where
    F: FnOnce(&str) -> Result<T, Self::Error>,
  {
    Err("unsupported")
  }
  fn read_bytes<T, F>(&mut self, _: &ColumnName, _: F) -> Result<T, Self::Error>
  where
    F: FnOnce(&[u8]) -> Result<T, Self::Error>,
  {
    Err("unsupported")
  }
  fn read_timestamp(&mut self, name: &ColumnName) -> Result<Timestamp, Self::Error> {
    if name == "exchange_ts_ns" {
      self.exchange_ts.take().ok_or("missing exchange_ts_ns")
    } else {
      Err("unknown timestamp column")
    }
  }
  fn read_date(&mut self, _: &ColumnName) -> Result<civil::Date, Self::Error> {
    Err("unsupported")
  }
  fn read_datetime(&mut self, _: &ColumnName) -> Result<civil::DateTime, Self::Error> {
    Err("unsupported")
  }
  fn read_decimal(&mut self, name: &ColumnName, spec: DecimalSpec) -> Result<i128, Self::Error> {
    if spec != PRICE_SPEC {
      return Err("decimal spec mismatch");
    }
    match name.as_str() {
      "price" => self.price.take().ok_or("missing price"),
      "size" => self.size.take().ok_or("missing size"),
      _ => Err("unknown decimal column"),
    }
  }
  fn finish(self) -> Result<(), Self::Error> {
    if self.trade_id.is_none()
      && self.exchange_ts.is_none()
      && self.price.is_none()
      && self.size.is_none()
    {
      Ok(())
    } else {
      Err("unread columns remaining")
    }
  }
}

fn roundtrip_oltp<R: Record>(record: &R) -> Result<R, &'static str> {
  let mut writer = TradeRowWriter::default();
  record.write_columns(&mut writer)?;
  let mut reader = writer.finish()?;
  let decoded = R::read_columns(&mut reader)?;
  reader.finish()?;
  Ok(decoded)
}

fn roundtrip_olap_batch<B: ColumnBatch>(batch: &B) -> Result<Vec<B::Row>, &'static str> {
  let mut out = Vec::with_capacity(batch.len());
  for idx in 0..batch.len() {
    let mut writer = TradeRowWriter::default();
    assert!(batch.write_row(idx, &mut writer)?);
    let mut reader = writer.finish()?;
    out.push(B::Row::read_columns(&mut reader)?);
    reader.finish()?;
  }
  Ok(out)
}

#[test]
fn dual_model_trade_works_in_both_oltp_and_olap_paths() {
  let ts1 = Timestamp::from_millisecond(1_700_000_000_000).unwrap();
  let ts2 = Timestamp::from_millisecond(1_700_000_000_250).unwrap();

  let t1 = Trade {
    trade_id: 1001,
    exchange_ts: ts1,
    price_mantissa: 65_000_000_000_000_000_000_000,
    size_mantissa: 500_000_000_000_000_000,
  };
  let t2 = Trade {
    trade_id: 1002,
    exchange_ts: ts2,
    price_mantissa: 65_010_000_000_000_000_000_000,
    size_mantissa: 1_250_000_000_000_000_000,
  };

  assert_eq!(<Trade as Record>::schema(), <Trade as Columnar>::schema());
  assert_eq!(t1.event_time(), ts1);
  let id_cow: IdCow<'_, Trade> = cower::Cow::borrowed(t1.id());
  assert_eq!(id_cow.into_owned(), 1001);

  assert_eq!(roundtrip_oltp(&t1).unwrap(), t1);

  let mut batch = TradeBatch::default();
  batch.extend_rows([t1, t2]).unwrap();
  assert_eq!(roundtrip_olap_batch(&batch).unwrap(), vec![t1, t2]);
  batch.clear();
  assert!(batch.is_empty());
}

#[test]
fn const_durable_names_and_composite_source_end_to_end() {
  const PIPE: PipelineName = PipelineName::new("perp-trades-archiver");
  const FIELD: FieldName = FieldName::new("exchangeTimestamp");
  assert_eq!(PIPE, "perp-trades-archiver");
  assert_eq!(FIELD, "exchangeTimestamp");

  struct VecSource<C, E>(VecDeque<SourceItem<C, E>>);

  impl<C: Checkpoint, E> MarketSource for VecSource<C, E> {
    type Checkpoint = C;
    type Event = E;
    type Filter = ();
    type Error = core::convert::Infallible;

    fn set_filter(&mut self, (): ()) -> Result<(), Self::Error> {
      Ok(())
    }

    fn seek(&mut self, _: Option<&Self::Checkpoint>) -> Result<(), Self::Error> {
      Ok(())
    }

    fn next_item(&mut self) -> NextItem<C, E, Self::Error> {
      Ok(self.0.pop_front())
    }
  }

  let ts = Timestamp::from_second(1_700_000_000).unwrap();
  let left = VecSource(VecDeque::from([
    SourceItem::Event(EventEnvelope::new(Some(ts), ts, 10u64, "hl")),
    SourceItem::Continuity(ContinuityEvent::EpochReset),
  ]));
  let right = VecSource(VecDeque::from([
    SourceItem::Continuity(ContinuityEvent::Gap(GapInfo::new(GapReason::SequenceGap))),
    SourceItem::Event(EventEnvelope::new(Some(ts), ts, (2u32, 99u64), 42u32)),
  ]));

  let mut composite = CompositeSource::new(left, right);
  assert!(matches!(
    composite.next_item().unwrap(),
    Some(VenueBranch::Left(SourceItem::Event(_)))
  ));
  assert!(matches!(
    composite.next_item().unwrap(),
    Some(VenueBranch::Right(SourceItem::Continuity(
      ContinuityEvent::Gap(_)
    )))
  ));
  assert!(matches!(
    composite.next_item().unwrap(),
    Some(VenueBranch::Left(SourceItem::Continuity(
      ContinuityEvent::EpochReset
    )))
  ));
  assert!(matches!(
    composite.next_item().unwrap(),
    Some(VenueBranch::Right(SourceItem::Event(_)))
  ));
  assert!(composite.next_item().unwrap().is_none());
}

#[test]
fn downstream_custom_id_implements_clone_policy() {
  use tidesift_proto::CloneStorage;

  #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
  struct CustomOrderId(u64);

  impl cower::ToOwned<ClonePolicy> for CustomOrderId {
    type Owned = Self;
    type Storage<'a> = CloneStorage<'a, Self>;
  }

  struct CustomOrder {
    id: CustomOrderId,
  }

  impl Identifiable for CustomOrder {
    type Id = CustomOrderId;
    type IdBorrow = CustomOrderId;
    type IdPolicy = ClonePolicy;

    fn id(&self) -> &Self::Id {
      &self.id
    }
  }

  let order = CustomOrder {
    id: CustomOrderId(777),
  };
  let cow: IdCow<'_, CustomOrder> = cower::Cow::borrowed(order.id());
  assert_eq!(cow.into_owned(), CustomOrderId(777));

  let tuple_cow: cower::Cow<'_, (u64, u32), ClonePolicy> = cower::Cow::borrowed(&(10u64, 2u32));
  assert_eq!(tuple_cow.into_owned(), (10u64, 2u32));
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_default_policy_identifiable_integration() {
  struct Account {
    address: String,
  }

  impl Identifiable for Account {
    type Id = String;
    type IdBorrow = str;
    type IdPolicy = cower::DefaultPolicy;

    fn id(&self) -> &Self::Id {
      &self.address
    }
  }

  let acct = Account {
    address: String::from("0xabc123"),
  };
  let cow: IdCow<'_, Account> = cower::Cow::borrowed(acct.id().as_str());
  assert_eq!(cow.as_ref(), "0xabc123");
  assert_eq!(cow.into_owned(), "0xabc123");
}

#[cfg(feature = "serde")]
#[test]
fn serde_core_types_roundtrip_without_requiring_alloc_feature() {
  fn from_json<T: serde::de::DeserializeOwned>(input: &str) -> serde_json::Result<T> {
    #[cfg(miri)]
    {
      serde_json::from_reader(input.as_bytes())
    }
    #[cfg(not(miri))]
    {
      serde_json::from_str(input)
    }
  }

  let ts = Timestamp::from_millisecond(1_700_000_000_500).unwrap();
  let item: SourceItem<u64, u32> = SourceItem::Event(EventEnvelope::new(Some(ts), ts, 5, 100));
  let json = serde_json::to_string(&item).unwrap();
  let decoded: SourceItem<u64, u32> = from_json(&json).unwrap();
  assert_eq!(decoded, item);

  let rollback: ContinuityEvent<u64> = ContinuityEvent::Rollback(123);
  let json_rb = serde_json::to_string(&rollback).unwrap();
  let decoded_rb: ContinuityEvent<u64> = from_json(&json_rb).unwrap();
  assert_eq!(decoded_rb, rollback);
}

#[cfg(feature = "async")]
#[test]
fn async_market_source_public_api() {
  use core::{
    future::{Future, ready},
    pin::pin,
    task::{Context, Poll, Waker},
  };
  use tidesift_proto::AsyncMarketSource;

  struct SingleAsync(Option<u64>);

  impl AsyncMarketSource for SingleAsync {
    type Checkpoint = u64;
    type Event = u64;
    type Filter = ();
    type Error = core::convert::Infallible;

    fn set_filter(&mut self, (): ()) -> impl Future<Output = Result<(), Self::Error>> {
      ready(Ok(()))
    }

    fn seek(&mut self, _: Option<&u64>) -> impl Future<Output = Result<(), Self::Error>> {
      ready(Ok(()))
    }

    fn next_item(&mut self) -> impl Future<Output = NextItem<u64, u64, Self::Error>> {
      async move {
        let item = self
          .0
          .take()
          .map(|v| SourceItem::Event(EventEnvelope::new(None, Timestamp::UNIX_EPOCH, v, v)));
        Ok(item)
      }
    }
  }

  let mut composite = CompositeSource::new(SingleAsync(Some(1)), SingleAsync(Some(2)));
  let mut cx = Context::from_waker(Waker::noop());

  let first = {
    let mut fut = pin!(composite.next_item_async());
    match fut.as_mut().poll(&mut cx) {
      Poll::Ready(res) => res.unwrap().unwrap(),
      Poll::Pending => panic!("ready source must complete immediately"),
    }
  };
  assert_eq!(
    *first.into_left().unwrap().into_event().unwrap().payload(),
    1
  );

  let second = {
    let mut fut = pin!(composite.next_item_async());
    match fut.as_mut().poll(&mut cx) {
      Poll::Ready(res) => res.unwrap().unwrap(),
      Poll::Pending => panic!("ready source must complete immediately"),
    }
  };
  assert_eq!(
    *second.into_right().unwrap().into_event().unwrap().payload(),
    2
  );
}
