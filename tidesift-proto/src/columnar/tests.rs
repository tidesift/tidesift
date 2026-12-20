use super::*;
use crate::{
  codec::{ColumnDef, ColumnReader, ColumnType, DecimalSpec, RecordSchema, RowCodec, dialect},
  name::ColumnName,
  record::Timestamped,
  time::{Timestamp, civil},
};

// Pure OLAP observation intentionally NOT implementing Identifiable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BookTick {
  ts: Timestamp,
  mid_price_ticks: i64,
}

const COL_TS: ColumnName = ColumnName::new("ts");
const COL_MID: ColumnName = ColumnName::new("mid_price_ticks");

const TICK_COLS: &[ColumnDef] = &[
  ColumnDef::new(COL_TS, ColumnType::Timestamp),
  ColumnDef::new(COL_MID, ColumnType::I64),
];

impl Timestamped for BookTick {
  fn event_time(&self) -> Timestamp {
    self.ts
  }
}

impl Columnar for BookTick {
  const TABLE: TableName = TableName::new("book_ticks");
}

impl<D: dialect::Dialect> RowCodec<D> for BookTick {
  fn schema() -> RecordSchema {
    RecordSchema::new(Self::TABLE, TICK_COLS)
  }

  fn write_columns<W>(&self, writer: &mut W) -> Result<(), W::Error>
  where
    W: ColumnWriter<Dialect = D>,
  {
    writer.write_timestamp(&COL_TS, self.ts)?;
    writer.write_i64(&COL_MID, self.mid_price_ticks)?;
    Ok(())
  }

  fn read_columns<R>(reader: &mut R) -> Result<Self, R::Error>
  where
    R: ColumnReader<Dialect = D>,
  {
    let ts = reader.read_timestamp(&COL_TS)?;
    let mid_price_ticks = reader.read_i64(&COL_MID)?;
    Ok(Self {
      ts,
      mid_price_ticks,
    })
  }
}

// Zero-allocation fixed-capacity SoA batch usable in pure `#![no_std]` pipelines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BatchFull;

struct FixedTickBatch<const N: usize> {
  len: usize,
  timestamps: [Timestamp; N],
  mid_prices: [i64; N],
}

impl<const N: usize> FixedTickBatch<N> {
  const fn new() -> Self {
    Self {
      len: 0,
      timestamps: [Timestamp::UNIX_EPOCH; N],
      mid_prices: [0; N],
    }
  }
}

impl<const N: usize> ColumnBatch for FixedTickBatch<N> {
  type Row = BookTick;
  type Error = BatchFull;

  fn len(&self) -> usize {
    self.len
  }

  fn push(&mut self, row: Self::Row) -> Result<(), Self::Error> {
    if self.len >= N {
      return Err(BatchFull);
    }
    self.timestamps[self.len] = row.ts;
    self.mid_prices[self.len] = row.mid_price_ticks;
    self.len += 1;
    Ok(())
  }

  fn clear(&mut self) {
    self.len = 0;
  }
}

impl<const N: usize, D: dialect::Dialect> ColumnBatchCodec<D> for FixedTickBatch<N> {
  fn write_row<W>(&self, index: usize, writer: &mut W) -> Result<bool, W::Error>
  where
    W: ColumnWriter<Dialect = D>,
  {
    if index >= self.len {
      return Ok(false);
    }
    writer.write_timestamp(&COL_TS, self.timestamps[index])?;
    writer.write_i64(&COL_MID, self.mid_prices[index])?;
    Ok(true)
  }
}

#[derive(Default)]
struct TickRowSink {
  ts: Option<Timestamp>,
  mid: Option<i64>,
}

impl ColumnWriter for TickRowSink {
  type Dialect = dialect::Parquet;
  type Output = BookTick;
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
  fn write_i64(&mut self, name: &ColumnName, value: i64) -> Result<(), Self::Error> {
    if name == "mid_price_ticks" {
      self.mid = Some(value);
      Ok(())
    } else {
      Err("unknown column")
    }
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
  fn write_u64(&mut self, _: &ColumnName, _: u64) -> Result<(), Self::Error> {
    Err("unsupported")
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
    if name == "ts" {
      self.ts = Some(value);
      Ok(())
    } else {
      Err("unknown column")
    }
  }
  fn write_date(&mut self, _: &ColumnName, _: civil::Date) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_datetime(&mut self, _: &ColumnName, _: civil::DateTime) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn write_decimal(&mut self, _: &ColumnName, _: i128, _: DecimalSpec) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn finish(self) -> Result<Self::Output, Self::Error> {
    Ok(BookTick {
      ts: self.ts.ok_or("missing ts")?,
      mid_price_ticks: self.mid.ok_or("missing mid_price_ticks")?,
    })
  }
}

#[test]
fn columnar_works_without_identifiable_and_fixed_soa_batch() {
  let ts1 = Timestamp::from_second(1_700_000_001).unwrap();
  let ts2 = Timestamp::from_second(1_700_000_002).unwrap();
  let tick1 = BookTick {
    ts: ts1,
    mid_price_ticks: 5_000_000,
  };
  let tick2 = BookTick {
    ts: ts2,
    mid_price_ticks: 5_000_150,
  };

  assert_eq!(BookTick::TABLE, "book_ticks");
  assert_eq!(
    <BookTick as RowCodec<dialect::Parquet>>::schema()
      .columns()
      .len(),
    2
  );
  assert_eq!(tick1.event_time(), ts1);

  let mut batch = FixedTickBatch::<2>::new();
  assert!(batch.is_empty());
  batch.extend_rows([tick1, tick2]).unwrap();
  assert_eq!(batch.len(), 2);
  assert!(!batch.is_empty());
  assert_eq!(batch.push(tick1), Err(BatchFull));

  let mut sink = TickRowSink::default();
  assert!(batch.write_row(0, &mut sink).unwrap());
  assert_eq!(sink.finish().unwrap(), tick1);

  let mut sink2 = TickRowSink::default();
  assert!(batch.write_row(1, &mut sink2).unwrap());
  assert_eq!(sink2.finish().unwrap(), tick2);

  let mut oob = TickRowSink::default();
  assert!(!batch.write_row(2, &mut oob).unwrap());

  batch.clear();
  assert!(batch.is_empty());
}
