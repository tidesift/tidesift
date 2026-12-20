//! Public API integration tests covering dual-model (`Record` + `Columnar`) structs with
//! dialect-specific `RowCodec` / `ColumnBatchCodec` / `ColumnAs` adapters, multi-venue
//! `CompositeSource`, const durable identifiers, `cower` policies, `async`, and `serde` feature
//! tiers.

use core::marker::PhantomData;
use std::collections::VecDeque;

use tidesift_proto::{
  ArraySource, Checkpoint, ClonePolicy, ColumnAs, ColumnBatch, ColumnBatchCodec, ColumnDef,
  ColumnName, ColumnReader, ColumnType, ColumnWriter, Columnar, CompositeSource, ContinuityEvent,
  DecimalSpec, EventEnvelope, FieldName, GapInfo, GapReason, IdCow, Identifiable, MarketSource,
  NextItem, NonNullColumnAs, PipelineName, Record, RecordSchema, RowCodec, Same, SourceItem,
  TableName, Timestamp, Timestamped, VenueBranch, cower, dialect, time::civil,
};

const TRADE_TABLE: TableName = TableName::new("trades");
const COL_ID: ColumnName = ColumnName::new("trade_id");
const COL_EXCHANGE_TS: ColumnName = ColumnName::new("exchange_ts_ns");
const COL_PRICE: ColumnName = ColumnName::new("price");
const COL_SIZE: ColumnName = ColumnName::new("size");
const PRICE_SPEC: DecimalSpec = DecimalSpec::new(38, 18);

/// Custom fixed-point decimal value persisted differently per dialect via `ColumnAs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FixedPrice(i128);

struct PriceCodec;

impl NonNullColumnAs<FixedPrice, dialect::Parquet> for PriceCodec {}
impl NonNullColumnAs<FixedPrice, dialect::Sqlite> for PriceCodec {}

impl ColumnAs<FixedPrice, dialect::Parquet> for PriceCodec {
  const COLUMN_TYPE: ColumnType = ColumnType::Decimal(PRICE_SPEC);

  fn write_column<W>(value: &FixedPrice, name: &ColumnName, writer: &mut W) -> Result<(), W::Error>
  where
    W: ColumnWriter<Dialect = dialect::Parquet>,
  {
    writer.write_decimal(name, value.0, PRICE_SPEC)
  }

  fn read_column<R>(name: &ColumnName, reader: &mut R) -> Result<FixedPrice, R::Error>
  where
    R: ColumnReader<Dialect = dialect::Parquet>,
  {
    reader.read_decimal(name, PRICE_SPEC).map(FixedPrice)
  }
}

impl ColumnAs<FixedPrice, dialect::Sqlite> for PriceCodec {
  const COLUMN_TYPE: ColumnType = ColumnType::Utf8;

  fn write_column<W>(value: &FixedPrice, name: &ColumnName, writer: &mut W) -> Result<(), W::Error>
  where
    W: ColumnWriter<Dialect = dialect::Sqlite>,
  {
    let text = format!("{}", value.0);
    writer.write_str(name, &text)
  }

  fn read_column<R>(name: &ColumnName, reader: &mut R) -> Result<FixedPrice, R::Error>
  where
    R: ColumnReader<Dialect = dialect::Sqlite>,
  {
    reader.read_str(name, |s| {
      s.parse::<i128>()
        .map(FixedPrice)
        .map_err(|_| R::invalid_value(name, "invalid decimal mantissa text"))
    })
  }
}

/// Dual-model business struct implementing both OLTP `Record` and OLAP `Columnar`, plus
/// dialect-aware `RowCodec<D>` for every dialect supported by `PriceCodec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Trade {
  trade_id: u64,
  exchange_ts: Timestamp,
  price: FixedPrice,
  size: FixedPrice,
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
}

impl Columnar for Trade {
  const TABLE: TableName = TRADE_TABLE;
}

impl<D: dialect::Dialect> RowCodec<D> for Trade
where
  PriceCodec: ColumnAs<FixedPrice, D>,
{
  fn schema() -> RecordSchema {
    RecordSchema::new(
      TRADE_TABLE,
      const {
        &[
          ColumnDef::new(COL_ID, ColumnType::U64),
          ColumnDef::new(COL_EXCHANGE_TS, ColumnType::Timestamp),
          ColumnDef::new(
            COL_PRICE,
            <PriceCodec as ColumnAs<FixedPrice, D>>::COLUMN_TYPE,
          ),
          ColumnDef::new(
            COL_SIZE,
            <PriceCodec as ColumnAs<FixedPrice, D>>::COLUMN_TYPE,
          ),
        ]
      },
    )
  }

  fn write_columns<W>(&self, writer: &mut W) -> Result<(), W::Error>
  where
    W: ColumnWriter<Dialect = D>,
  {
    Same::write_column(&self.trade_id, &COL_ID, writer)?;
    Same::write_column(&self.exchange_ts, &COL_EXCHANGE_TS, writer)?;
    PriceCodec::write_column(&self.price, &COL_PRICE, writer)?;
    PriceCodec::write_column(&self.size, &COL_SIZE, writer)?;
    Ok(())
  }

  fn read_columns<R>(reader: &mut R) -> Result<Self, R::Error>
  where
    R: ColumnReader<Dialect = D>,
  {
    Ok(Self {
      trade_id: Same::read_column(&COL_ID, reader)?,
      exchange_ts: Same::read_column(&COL_EXCHANGE_TS, reader)?,
      price: PriceCodec::read_column(&COL_PRICE, reader)?,
      size: PriceCodec::read_column(&COL_SIZE, reader)?,
    })
  }
}

/// Structure-of-Arrays columnar batch for `Trade`.
#[derive(Default)]
struct TradeBatch {
  trade_ids: Vec<u64>,
  exchange_timestamps: Vec<Timestamp>,
  prices: Vec<FixedPrice>,
  sizes: Vec<FixedPrice>,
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
    self.prices.push(row.price);
    self.sizes.push(row.size);
    Ok(())
  }

  fn clear(&mut self) {
    self.trade_ids.clear();
    self.exchange_timestamps.clear();
    self.prices.clear();
    self.sizes.clear();
  }
}

impl<D: dialect::Dialect> ColumnBatchCodec<D> for TradeBatch
where
  PriceCodec: ColumnAs<FixedPrice, D>,
{
  fn write_row<W>(&self, index: usize, writer: &mut W) -> Result<bool, W::Error>
  where
    W: ColumnWriter<Dialect = D>,
  {
    if index >= self.len() {
      return Ok(false);
    }
    Same::write_column(&self.trade_ids[index], &COL_ID, writer)?;
    Same::write_column(&self.exchange_timestamps[index], &COL_EXCHANGE_TS, writer)?;
    PriceCodec::write_column(&self.prices[index], &COL_PRICE, writer)?;
    PriceCodec::write_column(&self.sizes[index], &COL_SIZE, writer)?;
    Ok(true)
  }
}

struct TradeRowWriter<D> {
  trade_id: Option<u64>,
  exchange_ts: Option<Timestamp>,
  price_dec: Option<i128>,
  size_dec: Option<i128>,
  price_str: Option<String>,
  size_str: Option<String>,
  _dialect: PhantomData<D>,
}

impl<D> Default for TradeRowWriter<D> {
  fn default() -> Self {
    Self {
      trade_id: None,
      exchange_ts: None,
      price_dec: None,
      size_dec: None,
      price_str: None,
      size_str: None,
      _dialect: PhantomData,
    }
  }
}

struct TradeRowReader<D> {
  trade_id: Option<u64>,
  exchange_ts: Option<Timestamp>,
  price_dec: Option<i128>,
  size_dec: Option<i128>,
  price_str: Option<String>,
  size_str: Option<String>,
  _dialect: PhantomData<D>,
}

impl<D: dialect::Dialect> ColumnWriter for TradeRowWriter<D> {
  type Dialect = D;
  type Output = TradeRowReader<D>;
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
  fn write_str(&mut self, name: &ColumnName, value: &str) -> Result<(), Self::Error> {
    match name.as_str() {
      "price" => {
        self.price_str = Some(String::from(value));
        Ok(())
      }
      "size" => {
        self.size_str = Some(String::from(value));
        Ok(())
      }
      _ => Err("unknown str column"),
    }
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
        self.price_dec = Some(mantissa);
        Ok(())
      }
      "size" => {
        self.size_dec = Some(mantissa);
        Ok(())
      }
      _ => Err("unknown decimal column"),
    }
  }
  fn finish(self) -> Result<Self::Output, Self::Error> {
    let has_price = self.price_dec.is_some() || self.price_str.is_some();
    let has_size = self.size_dec.is_some() || self.size_str.is_some();
    if self.trade_id.is_some() && self.exchange_ts.is_some() && has_price && has_size {
      Ok(TradeRowReader {
        trade_id: self.trade_id,
        exchange_ts: self.exchange_ts,
        price_dec: self.price_dec,
        size_dec: self.size_dec,
        price_str: self.price_str,
        size_str: self.size_str,
        _dialect: PhantomData,
      })
    } else {
      Err("incomplete trade row")
    }
  }
}

impl<D: dialect::Dialect> ColumnReader for TradeRowReader<D> {
  type Dialect = D;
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
  fn read_str<T, F>(&mut self, name: &ColumnName, visit: F) -> Result<T, Self::Error>
  where
    F: FnOnce(&str) -> Result<T, Self::Error>,
  {
    let s = match name.as_str() {
      "price" => self.price_str.take().ok_or("missing price str")?,
      "size" => self.size_str.take().ok_or("missing size str")?,
      _ => return Err("unknown str column"),
    };
    visit(&s)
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
      "price" => self.price_dec.take().ok_or("missing price"),
      "size" => self.size_dec.take().ok_or("missing size"),
      _ => Err("unknown decimal column"),
    }
  }
  fn finish(self) -> Result<(), Self::Error> {
    if self.trade_id.is_none()
      && self.exchange_ts.is_none()
      && self.price_dec.is_none()
      && self.size_dec.is_none()
      && self.price_str.is_none()
      && self.size_str.is_none()
    {
      Ok(())
    } else {
      Err("unread columns remaining")
    }
  }
}

fn roundtrip_oltp<D: dialect::Dialect, R: Record + RowCodec<D>>(
  record: &R,
) -> Result<R, &'static str> {
  let mut writer = TradeRowWriter::<D>::default();
  record.write_columns(&mut writer)?;
  let mut reader = writer.finish()?;
  let decoded = R::read_columns(&mut reader)?;
  reader.finish()?;
  Ok(decoded)
}

fn roundtrip_olap_batch<D, B>(batch: &B) -> Result<Vec<B::Row>, &'static str>
where
  D: dialect::Dialect,
  B: ColumnBatchCodec<D>,
  B::Row: RowCodec<D>,
{
  let mut out = Vec::with_capacity(batch.len());
  for idx in 0..batch.len() {
    let mut writer = TradeRowWriter::<D>::default();
    assert!(batch.write_row(idx, &mut writer)?);
    let mut reader = writer.finish()?;
    out.push(B::Row::read_columns(&mut reader)?);
    reader.finish()?;
  }
  Ok(out)
}

#[test]
fn dual_model_trade_works_across_multiple_dialects_and_schemas() {
  let ts1 = Timestamp::from_millisecond(1_700_000_000_000).unwrap();
  let ts2 = Timestamp::from_millisecond(1_700_000_000_250).unwrap();

  let t1 = Trade {
    trade_id: 1001,
    exchange_ts: ts1,
    price: FixedPrice(65_000_000_000_000_000_000_000),
    size: FixedPrice(500_000_000_000_000_000),
  };
  let t2 = Trade {
    trade_id: 1002,
    exchange_ts: ts2,
    price: FixedPrice(65_010_000_000_000_000_000_000),
    size: FixedPrice(1_250_000_000_000_000_000),
  };

  let parquet_schema = <Trade as RowCodec<dialect::Parquet>>::schema();
  let sqlite_schema = <Trade as RowCodec<dialect::Sqlite>>::schema();
  assert_eq!(parquet_schema.table(), "trades");
  assert_eq!(
    parquet_schema.column("price").unwrap().column_type(),
    ColumnType::Decimal(PRICE_SPEC)
  );
  assert_eq!(
    sqlite_schema.column("price").unwrap().column_type(),
    ColumnType::Utf8
  );

  assert_eq!(t1.event_time(), ts1);
  let id_cow: IdCow<'_, Trade> = cower::Cow::borrowed(t1.id());
  assert_eq!(id_cow.into_owned(), 1001);

  assert_eq!(roundtrip_oltp::<dialect::Parquet, _>(&t1).unwrap(), t1);
  assert_eq!(roundtrip_oltp::<dialect::Sqlite, _>(&t1).unwrap(), t1);

  let mut batch = TradeBatch::default();
  batch.extend_rows([t1, t2]).unwrap();
  assert_eq!(
    roundtrip_olap_batch::<dialect::Parquet, _>(&batch).unwrap(),
    vec![t1, t2]
  );
  assert_eq!(
    roundtrip_olap_batch::<dialect::Sqlite, _>(&batch).unwrap(),
    vec![t1, t2]
  );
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

/// Venue emitting `remaining` events whose payload is the venue `id`.
struct IdSource {
  id: u8,
  remaining: u64,
}

impl MarketSource for IdSource {
  type Checkpoint = u64;
  type Event = u8;
  type Filter = ();
  type Error = core::convert::Infallible;

  fn set_filter(&mut self, (): ()) -> Result<(), Self::Error> {
    Ok(())
  }

  fn seek(&mut self, _: Option<&u64>) -> Result<(), Self::Error> {
    Ok(())
  }

  fn next_item(&mut self) -> NextItem<u64, u8, Self::Error> {
    if self.remaining == 0 {
      return Ok(None);
    }
    self.remaining -= 1;
    Ok(Some(SourceItem::Event(EventEnvelope::new(
      None,
      Timestamp::UNIX_EPOCH,
      self.remaining,
      self.id,
    ))))
  }
}

fn id_source(id: u8, remaining: u64) -> IdSource {
  IdSource { id, remaining }
}

fn payload(item: SourceItem<u64, u8>) -> u8 {
  *item.into_event().unwrap().payload()
}

#[test]
fn composite_source_macro_builds_balanced_trees_in_leaf_order() {
  type Pair = CompositeSource<IdSource, IdSource>;

  let single: IdSource = tidesift_proto::composite_source!(id_source(9, 1));
  assert_eq!(single.id, 9);

  let mut pair: Pair = tidesift_proto::composite_source!(id_source(0, 1), id_source(1, 1),);
  assert_eq!(
    payload(pair.next_item().unwrap().unwrap().into_left().unwrap()),
    0
  );
  assert_eq!(
    payload(pair.next_item().unwrap().unwrap().into_right().unwrap()),
    1
  );

  // Five venues pair into depth 3 = ceil(log2(5)), keeping argument order as leaf order.
  let mut tree: CompositeSource<CompositeSource<Pair, Pair>, IdSource> = tidesift_proto::composite_source!(
    id_source(0, 2),
    id_source(1, 2),
    id_source(2, 2),
    id_source(3, 2),
    id_source(4, 2),
  );
  let mut order = Vec::new();
  while let Some(branch) = tree.next_item().unwrap() {
    let id = match branch {
      VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(item) | VenueBranch::Right(item))) => {
        payload(item)
      }
      VenueBranch::Left(VenueBranch::Right(VenueBranch::Left(item) | VenueBranch::Right(item))) => {
        payload(item)
      }
      VenueBranch::Right(item) => payload(item),
    };
    order.push(id);
  }
  assert_eq!(order, vec![0, 1, 2, 3, 4, 0, 1, 2, 3, 4]);

  // Array slots join the tree-wide round-robin as individual leaves.
  let mut mixed: CompositeSource<ArraySource<IdSource, 2>, IdSource> = tidesift_proto::composite_source!(
    ArraySource::new([id_source(0, 1), id_source(1, 1)]),
    id_source(2, 1),
  );
  let mut mixed_order = Vec::new();
  while let Some(branch) = mixed.next_item().unwrap() {
    let id = match branch {
      VenueBranch::Left(item) => payload(item.into_value()),
      VenueBranch::Right(item) => payload(item),
    };
    mixed_order.push(id);
  }
  assert_eq!(mixed_order, vec![0, 1, 2]);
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

#[cfg(feature = "serde")]
#[test]
fn serde_packed_numeric_and_byte_field_identifiers_roundtrip() {
  use serde::de::{self, Deserialize, Deserializer, MapAccess, Visitor};

  enum PackedKey {
    Index(u64),
    Bytes(&'static [u8]),
  }

  struct KeyDeserializer(PackedKey);

  impl<'de> Deserializer<'de> for KeyDeserializer {
    type Error = serde_json::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
      match self.0 {
        PackedKey::Index(i) => visitor.visit_u64(i),
        PackedKey::Bytes(b) => visitor.visit_bytes(b),
      }
    }

    serde::forward_to_deserialize_any! {
      bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
      bytes byte_buf option unit unit_struct newtype_struct seq tuple
      tuple_struct map struct enum identifier ignored_any
    }
  }

  struct PackedMap {
    iter: std::vec::IntoIter<(PackedKey, serde_json::Value)>,
    pending: Option<serde_json::Value>,
  }

  impl<'de> MapAccess<'de> for PackedMap {
    type Error = serde_json::Error;

    fn next_key_seed<K: de::DeserializeSeed<'de>>(
      &mut self,
      seed: K,
    ) -> Result<Option<K::Value>, Self::Error> {
      match self.iter.next() {
        Some((key, value)) => {
          self.pending = Some(value);
          seed.deserialize(KeyDeserializer(key)).map(Some)
        }
        None => Ok(None),
      }
    }

    fn next_value_seed<V: de::DeserializeSeed<'de>>(
      &mut self,
      seed: V,
    ) -> Result<V::Value, Self::Error> {
      let value = self.pending.take().expect("next_value called without key");
      seed.deserialize(value)
    }
  }

  struct PackedStruct(Vec<(PackedKey, serde_json::Value)>);

  impl<'de> Deserializer<'de> for PackedStruct {
    type Error = serde_json::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
      visitor.visit_map(PackedMap {
        iter: self.0.into_iter(),
        pending: None,
      })
    }

    serde::forward_to_deserialize_any! {
      bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
      bytes byte_buf option unit unit_struct newtype_struct seq tuple
      tuple_struct map struct enum identifier ignored_any
    }
  }

  // DecimalSpec via numeric indices (including unknown index 99) and byte identifiers.
  let dec = DecimalSpec::deserialize(PackedStruct(vec![
    (PackedKey::Index(0), serde_json::to_value(38u8).unwrap()),
    (PackedKey::Index(1), serde_json::to_value(18i8).unwrap()),
    (
      PackedKey::Index(99),
      serde_json::to_value("ignored").unwrap(),
    ),
  ]))
  .unwrap();
  assert_eq!(dec, DecimalSpec::new(38, 18));

  let dec_bytes = DecimalSpec::deserialize(PackedStruct(vec![
    (
      PackedKey::Bytes(b"precision"),
      serde_json::to_value(12u8).unwrap(),
    ),
    (
      PackedKey::Bytes(b"scale"),
      serde_json::to_value(-2i8).unwrap(),
    ),
  ]))
  .unwrap();
  assert_eq!(dec_bytes, DecimalSpec::new(12, -2));

  // Duplicate numeric field index is rejected.
  assert!(
    DecimalSpec::deserialize(PackedStruct(vec![
      (PackedKey::Index(0), serde_json::to_value(10u8).unwrap()),
      (PackedKey::Index(0), serde_json::to_value(10u8).unwrap()),
      (PackedKey::Index(1), serde_json::to_value(2i8).unwrap()),
    ]))
    .is_err()
  );

  // GapInfo via numeric indices.
  let ts1 = Timestamp::from_second(1_700_000_000).unwrap();
  let ts2 = Timestamp::from_second(1_700_000_010).unwrap();
  let gap = GapInfo::deserialize(PackedStruct(vec![
    (
      PackedKey::Index(0),
      serde_json::to_value(GapReason::Reconnect).unwrap(),
    ),
    (
      PackedKey::Index(1),
      serde_json::to_value(Some(ts1)).unwrap(),
    ),
    (
      PackedKey::Index(2),
      serde_json::to_value(Some(ts2)).unwrap(),
    ),
    (
      PackedKey::Index(3),
      serde_json::to_value(Some(5u64)).unwrap(),
    ),
    (PackedKey::Index(42), serde_json::to_value(true).unwrap()),
  ]))
  .unwrap();
  assert_eq!(
    gap,
    GapInfo::new(GapReason::Reconnect)
      .with_from_timestamp(ts1)
      .with_to_timestamp(ts2)
      .with_missed_count(5)
  );

  // EventEnvelope via numeric indices and byte keys.
  let env = EventEnvelope::<u64, i32>::deserialize(PackedStruct(vec![
    (
      PackedKey::Index(0),
      serde_json::to_value(Some(ts1)).unwrap(),
    ),
    (PackedKey::Index(1), serde_json::to_value(ts2).unwrap()),
    (PackedKey::Index(2), serde_json::to_value(77u64).unwrap()),
    (PackedKey::Index(3), serde_json::to_value(-9i32).unwrap()),
    (
      PackedKey::Bytes(b"extra"),
      serde_json::to_value(0u8).unwrap(),
    ),
  ]))
  .unwrap();
  assert_eq!(env, EventEnvelope::new(Some(ts1), ts2, 77u64, -9i32));

  // ColumnDef and RecordSchema via numeric indices when heap allocation is enabled.
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    let col_def = ColumnDef::deserialize(PackedStruct(vec![
      (PackedKey::Index(0), serde_json::to_value("price").unwrap()),
      (
        PackedKey::Index(1),
        serde_json::to_value(ColumnType::Decimal(PRICE_SPEC)).unwrap(),
      ),
      (PackedKey::Index(2), serde_json::to_value(true).unwrap()),
      (PackedKey::Index(9), serde_json::to_value(123).unwrap()),
    ]))
    .unwrap();
    assert_eq!(
      col_def,
      ColumnDef::new(ColumnName::new("price"), ColumnType::Decimal(PRICE_SPEC)).with_nullable(true)
    );

    let schema = RecordSchema::deserialize(PackedStruct(vec![
      (PackedKey::Index(0), serde_json::to_value("trades").unwrap()),
      (
        PackedKey::Index(1),
        serde_json::to_value(vec![col_def.clone()]).unwrap(),
      ),
      (
        PackedKey::Bytes(b"ignored"),
        serde_json::to_value(false).unwrap(),
      ),
    ]))
    .unwrap();
    assert_eq!(schema.table(), "trades");
    assert_eq!(schema.columns(), &[col_def]);
  }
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

  struct SingleAsync {
    value: Option<u64>,
    eof: bool,
  }

  impl SingleAsync {
    fn new(value: u64) -> Self {
      Self {
        value: Some(value),
        eof: false,
      }
    }
  }

  impl AsyncMarketSource for SingleAsync {
    type Checkpoint = u64;
    type Event = u64;
    type Filter = ();
    type Error = core::convert::Infallible;

    fn set_filter(&mut self, (): ()) -> impl Future<Output = Result<(), Self::Error>> {
      ready(Ok(()))
    }

    fn seek(&mut self, _: Option<&u64>) -> impl Future<Output = Result<(), Self::Error>> {
      self.eof = false;
      ready(Ok(()))
    }

    fn poll_next_item(&mut self, _cx: &mut Context<'_>) -> Poll<NextItem<u64, u64, Self::Error>> {
      assert!(!self.eof, "polled after EOF");
      match self.value.take() {
        Some(v) => Poll::Ready(Ok(Some(SourceItem::Event(EventEnvelope::new(
          None,
          Timestamp::UNIX_EPOCH,
          v,
          v,
        ))))),
        None => {
          self.eof = true;
          Poll::Ready(Ok(None))
        }
      }
    }
  }

  let mut single = SingleAsync::new(99);
  let mut cx = Context::from_waker(Waker::noop());
  {
    let mut fut = pin!(single.next_item());
    match fut.as_mut().poll(&mut cx) {
      Poll::Ready(Ok(Some(SourceItem::Event(env)))) => assert_eq!(*env.payload(), 99),
      _ => panic!("expected ready event from default RPITIT next_item"),
    }
  }

  let mut composite = CompositeSource::new(SingleAsync::new(1), SingleAsync::new(2));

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

  let end = {
    let mut fut = pin!(composite.next_item_async());
    match fut.as_mut().poll(&mut cx) {
      Poll::Ready(res) => res.unwrap(),
      Poll::Pending => panic!("both finished branches must yield Ok(None)"),
    }
  };
  assert!(end.is_none());
  assert!(composite.is_left_eof());
  assert!(composite.is_right_eof());
}
