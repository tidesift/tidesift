use core::cell::Cell;

use super::*;
use crate::{
  codec::{
    ColumnDef, ColumnReader, ColumnType, ColumnWriter, DecimalSpec, RecordSchema, RowCodec, dialect,
  },
  id::ClonePolicy,
  name::ColumnName,
  time::civil,
};

struct LocalOrder<'a> {
  order_id: u64,
  event_ts: Timestamp,
  _not_sync: Cell<&'a u8>,
}

impl Identifiable for LocalOrder<'_> {
  type Id = u64;
  type IdBorrow = u64;
  type IdPolicy = ClonePolicy;

  fn id(&self) -> &Self::Id {
    &self.order_id
  }
}

impl Timestamped for LocalOrder<'_> {
  fn event_time(&self) -> Timestamp {
    self.event_ts
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PositionSnapshot {
  account_id: u64,
  size_lot: i64,
  updated_at: Timestamp,
}

impl Identifiable for PositionSnapshot {
  type Id = u64;
  type IdBorrow = u64;
  type IdPolicy = ClonePolicy;

  fn id(&self) -> &Self::Id {
    &self.account_id
  }
}

impl Timestamped for PositionSnapshot {
  fn event_time(&self) -> Timestamp {
    self.updated_at
  }
}

const COL_ACCOUNT_ID: ColumnName = ColumnName::new("account_id");
const COL_SIZE_LOT: ColumnName = ColumnName::new("size_lot");
const COL_UPDATED_AT: ColumnName = ColumnName::new("updated_at");

const POSITION_COLS: &[ColumnDef] = &[
  ColumnDef::new(COL_ACCOUNT_ID, ColumnType::U64),
  ColumnDef::new(COL_SIZE_LOT, ColumnType::I64),
  ColumnDef::new(COL_UPDATED_AT, ColumnType::Timestamp),
];

impl Record for PositionSnapshot {
  const TABLE: TableName = TableName::new("positions");
}

impl<D: dialect::Dialect> RowCodec<D> for PositionSnapshot {
  fn schema() -> RecordSchema {
    RecordSchema::new(Self::TABLE, POSITION_COLS)
  }

  fn write_columns<W>(&self, writer: &mut W) -> Result<(), W::Error>
  where
    W: ColumnWriter<Dialect = D>,
  {
    writer.write_u64(&COL_ACCOUNT_ID, self.account_id)?;
    writer.write_i64(&COL_SIZE_LOT, self.size_lot)?;
    writer.write_timestamp(&COL_UPDATED_AT, self.updated_at)?;
    Ok(())
  }

  fn read_columns<R>(reader: &mut R) -> Result<Self, R::Error>
  where
    R: ColumnReader<Dialect = D>,
  {
    let account_id = reader.read_u64(&COL_ACCOUNT_ID)?;
    let size_lot = reader.read_i64(&COL_SIZE_LOT)?;
    let updated_at = reader.read_timestamp(&COL_UPDATED_AT)?;
    Ok(Self {
      account_id,
      size_lot,
      updated_at,
    })
  }
}

#[derive(Default)]
struct PositionWriter {
  account_id: Option<u64>,
  size_lot: Option<i64>,
  updated_at: Option<Timestamp>,
}

struct PositionReader {
  account_id: Option<u64>,
  size_lot: Option<i64>,
  updated_at: Option<Timestamp>,
}

impl ColumnWriter for PositionWriter {
  type Dialect = dialect::Memory;
  type Output = PositionReader;
  type Error = &'static str;

  fn invalid_value(_name: &ColumnName, reason: &'static str) -> Self::Error {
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
    if name == "size_lot" {
      self.size_lot = Some(value);
      Ok(())
    } else {
      Err("unknown i64 column")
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
  fn write_u64(&mut self, name: &ColumnName, value: u64) -> Result<(), Self::Error> {
    if name == "account_id" {
      self.account_id = Some(value);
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
    if name == "updated_at" {
      self.updated_at = Some(value);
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
  fn write_decimal(&mut self, _: &ColumnName, _: i128, _: DecimalSpec) -> Result<(), Self::Error> {
    Err("unsupported")
  }
  fn finish(self) -> Result<Self::Output, Self::Error> {
    if self.account_id.is_some() && self.size_lot.is_some() && self.updated_at.is_some() {
      Ok(PositionReader {
        account_id: self.account_id,
        size_lot: self.size_lot,
        updated_at: self.updated_at,
      })
    } else {
      Err("incomplete record")
    }
  }
}

impl ColumnReader for PositionReader {
  type Dialect = dialect::Memory;
  type Error = &'static str;

  fn invalid_value(_name: &ColumnName, reason: &'static str) -> Self::Error {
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
  fn read_i64(&mut self, name: &ColumnName) -> Result<i64, Self::Error> {
    if name == "size_lot" {
      self.size_lot.take().ok_or("missing size_lot")
    } else {
      Err("unknown i64 column")
    }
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
    if name == "account_id" {
      self.account_id.take().ok_or("missing account_id")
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
    if name == "updated_at" {
      self.updated_at.take().ok_or("missing updated_at")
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
  fn read_decimal(&mut self, _: &ColumnName, _: DecimalSpec) -> Result<i128, Self::Error> {
    Err("unsupported")
  }
  fn finish(self) -> Result<(), Self::Error> {
    if self.account_id.is_none() && self.size_lot.is_none() && self.updated_at.is_none() {
      Ok(())
    } else {
      Err("unread columns remaining")
    }
  }
}

#[test]
fn record_roundtrip_and_timestamped() {
  let ts = Timestamp::from_second(1_700_000_000).unwrap();
  let original = PositionSnapshot {
    account_id: 77,
    size_lot: -250,
    updated_at: ts,
  };

  assert_eq!(PositionSnapshot::TABLE, "positions");
  assert_eq!(
    <PositionSnapshot as RowCodec<dialect::Memory>>::schema()
      .columns()
      .len(),
    3
  );
  assert_eq!(*original.id(), 77);
  assert_eq!(original.event_time(), ts);

  let mut writer = PositionWriter::default();
  original.write_columns(&mut writer).unwrap();
  let mut reader = writer.finish().unwrap();
  let decoded = PositionSnapshot::read_columns(&mut reader).unwrap();
  reader.finish().unwrap();
  assert_eq!(decoded, original);

  // Local !Send/!Sync entity still implements Identifiable + Timestamped cleanly.
  let marker = 1u8;
  let local = LocalOrder {
    order_id: 5,
    event_ts: ts,
    _not_sync: Cell::new(&marker),
  };
  assert_eq!(*local.id(), 5);
  assert_eq!(local.event_time(), ts);
}
