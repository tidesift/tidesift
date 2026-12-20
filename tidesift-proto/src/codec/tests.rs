use core::{marker::PhantomData, mem::size_of};
use std::{collections::BTreeMap, string::String, vec::Vec};

use super::{dialect::Dialect, *};

#[derive(Debug, Clone, PartialEq)]
enum MockCell {
  Null,
  Bool(bool),
  I8(i8),
  I16(i16),
  I32(i32),
  I64(i64),
  I128(i128),
  U8(u8),
  U16(u16),
  U32(u32),
  U64(u64),
  U128(u128),
  F32(f32),
  F64(f64),
  Str(String),
  Bytes(Vec<u8>),
  Timestamp(Timestamp),
  Date(civil::Date),
  DateTime(civil::DateTime),
  Decimal(i128, DecimalSpec),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MockCodecError {
  InvalidValue(String, &'static str),
  Incomplete(usize, usize),
  MissingColumn(String),
  TypeMismatch(String),
  UnexpectedNull(String),
  UnreadColumns(usize),
}

struct MockWriter<D> {
  expected: usize,
  cells: BTreeMap<String, MockCell>,
  _dialect: PhantomData<D>,
}

impl<D: Dialect> MockWriter<D> {
  fn new(expected: usize) -> Self {
    Self {
      expected,
      cells: BTreeMap::new(),
      _dialect: PhantomData,
    }
  }
}

impl<D: Dialect> ColumnWriter for MockWriter<D> {
  type Dialect = D;
  type Output = BTreeMap<String, MockCell>;
  type Error = MockCodecError;

  fn invalid_value(name: &ColumnName, reason: &'static str) -> Self::Error {
    MockCodecError::InvalidValue(String::from(name.as_str()), reason)
  }

  fn write_null(&mut self, name: &ColumnName) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::Null);
    Ok(())
  }

  fn write_bool(&mut self, name: &ColumnName, value: bool) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::Bool(value));
    Ok(())
  }

  fn write_i8(&mut self, name: &ColumnName, value: i8) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::I8(value));
    Ok(())
  }

  fn write_i16(&mut self, name: &ColumnName, value: i16) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::I16(value));
    Ok(())
  }

  fn write_i32(&mut self, name: &ColumnName, value: i32) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::I32(value));
    Ok(())
  }

  fn write_i64(&mut self, name: &ColumnName, value: i64) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::I64(value));
    Ok(())
  }

  fn write_i128(&mut self, name: &ColumnName, value: i128) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::I128(value));
    Ok(())
  }

  fn write_u8(&mut self, name: &ColumnName, value: u8) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::U8(value));
    Ok(())
  }

  fn write_u16(&mut self, name: &ColumnName, value: u16) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::U16(value));
    Ok(())
  }

  fn write_u32(&mut self, name: &ColumnName, value: u32) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::U32(value));
    Ok(())
  }

  fn write_u64(&mut self, name: &ColumnName, value: u64) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::U64(value));
    Ok(())
  }

  fn write_u128(&mut self, name: &ColumnName, value: u128) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::U128(value));
    Ok(())
  }

  fn write_f32(&mut self, name: &ColumnName, value: f32) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::F32(value));
    Ok(())
  }

  fn write_f64(&mut self, name: &ColumnName, value: f64) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::F64(value));
    Ok(())
  }

  fn write_str(&mut self, name: &ColumnName, value: &str) -> Result<(), Self::Error> {
    self.cells.insert(
      String::from(name.as_str()),
      MockCell::Str(String::from(value)),
    );
    Ok(())
  }

  fn write_bytes(&mut self, name: &ColumnName, value: &[u8]) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::Bytes(value.to_vec()));
    Ok(())
  }

  fn write_timestamp(&mut self, name: &ColumnName, value: Timestamp) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::Timestamp(value));
    Ok(())
  }

  fn write_date(&mut self, name: &ColumnName, value: civil::Date) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::Date(value));
    Ok(())
  }

  fn write_datetime(
    &mut self,
    name: &ColumnName,
    value: civil::DateTime,
  ) -> Result<(), Self::Error> {
    self
      .cells
      .insert(String::from(name.as_str()), MockCell::DateTime(value));
    Ok(())
  }

  fn write_decimal(
    &mut self,
    name: &ColumnName,
    mantissa: i128,
    spec: DecimalSpec,
  ) -> Result<(), Self::Error> {
    self.cells.insert(
      String::from(name.as_str()),
      MockCell::Decimal(mantissa, spec),
    );
    Ok(())
  }

  fn finish(self) -> Result<Self::Output, Self::Error> {
    if self.cells.len() != self.expected {
      return Err(MockCodecError::Incomplete(self.cells.len(), self.expected));
    }
    Ok(self.cells)
  }
}

struct MockReader<D> {
  cells: BTreeMap<String, MockCell>,
  _dialect: PhantomData<D>,
}

impl<D: Dialect> MockReader<D> {
  fn new(cells: BTreeMap<String, MockCell>) -> Self {
    Self {
      cells,
      _dialect: PhantomData,
    }
  }

  fn take(&mut self, name: &ColumnName) -> Result<MockCell, MockCodecError> {
    self
      .cells
      .remove(name.as_str())
      .ok_or_else(|| MockCodecError::MissingColumn(String::from(name.as_str())))
  }
}

impl<D: Dialect> ColumnReader for MockReader<D> {
  type Dialect = D;
  type Error = MockCodecError;

  fn invalid_value(name: &ColumnName, reason: &'static str) -> Self::Error {
    MockCodecError::InvalidValue(String::from(name.as_str()), reason)
  }

  fn read_is_null(&mut self, name: &ColumnName) -> Result<bool, Self::Error> {
    match self.cells.get(name.as_str()) {
      Some(MockCell::Null) => {
        self.cells.remove(name.as_str());
        Ok(true)
      }
      Some(_) => Ok(false),
      None => Err(MockCodecError::MissingColumn(String::from(name.as_str()))),
    }
  }

  fn read_bool(&mut self, name: &ColumnName) -> Result<bool, Self::Error> {
    match self.take(name)? {
      MockCell::Bool(v) => Ok(v),
      MockCell::Null => Err(MockCodecError::UnexpectedNull(String::from(name.as_str()))),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_i8(&mut self, name: &ColumnName) -> Result<i8, Self::Error> {
    match self.take(name)? {
      MockCell::I8(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_i16(&mut self, name: &ColumnName) -> Result<i16, Self::Error> {
    match self.take(name)? {
      MockCell::I16(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_i32(&mut self, name: &ColumnName) -> Result<i32, Self::Error> {
    match self.take(name)? {
      MockCell::I32(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_i64(&mut self, name: &ColumnName) -> Result<i64, Self::Error> {
    match self.take(name)? {
      MockCell::I64(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_i128(&mut self, name: &ColumnName) -> Result<i128, Self::Error> {
    match self.take(name)? {
      MockCell::I128(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_u8(&mut self, name: &ColumnName) -> Result<u8, Self::Error> {
    match self.take(name)? {
      MockCell::U8(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_u16(&mut self, name: &ColumnName) -> Result<u16, Self::Error> {
    match self.take(name)? {
      MockCell::U16(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_u32(&mut self, name: &ColumnName) -> Result<u32, Self::Error> {
    match self.take(name)? {
      MockCell::U32(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_u64(&mut self, name: &ColumnName) -> Result<u64, Self::Error> {
    match self.take(name)? {
      MockCell::U64(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_u128(&mut self, name: &ColumnName) -> Result<u128, Self::Error> {
    match self.take(name)? {
      MockCell::U128(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_f32(&mut self, name: &ColumnName) -> Result<f32, Self::Error> {
    match self.take(name)? {
      MockCell::F32(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_f64(&mut self, name: &ColumnName) -> Result<f64, Self::Error> {
    match self.take(name)? {
      MockCell::F64(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_str<T, F>(&mut self, name: &ColumnName, visit: F) -> Result<T, Self::Error>
  where
    F: FnOnce(&str) -> Result<T, Self::Error>,
  {
    match self.take(name)? {
      MockCell::Str(s) => visit(&s),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_bytes<T, F>(&mut self, name: &ColumnName, visit: F) -> Result<T, Self::Error>
  where
    F: FnOnce(&[u8]) -> Result<T, Self::Error>,
  {
    match self.take(name)? {
      MockCell::Bytes(b) => visit(&b),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_timestamp(&mut self, name: &ColumnName) -> Result<Timestamp, Self::Error> {
    match self.take(name)? {
      MockCell::Timestamp(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_date(&mut self, name: &ColumnName) -> Result<civil::Date, Self::Error> {
    match self.take(name)? {
      MockCell::Date(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_datetime(&mut self, name: &ColumnName) -> Result<civil::DateTime, Self::Error> {
    match self.take(name)? {
      MockCell::DateTime(v) => Ok(v),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn read_decimal(&mut self, name: &ColumnName, spec: DecimalSpec) -> Result<i128, Self::Error> {
    match self.take(name)? {
      MockCell::Decimal(m, s) if s == spec => Ok(m),
      _ => Err(MockCodecError::TypeMismatch(String::from(name.as_str()))),
    }
  }

  fn finish(self) -> Result<(), Self::Error> {
    if !self.cells.is_empty() {
      return Err(MockCodecError::UnreadColumns(self.cells.len()));
    }
    Ok(())
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FixedPrice(i128);

struct PriceCodec;

const PRICE_SPEC: DecimalSpec = DecimalSpec::new(38, 18);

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
    let text = std::format!("{}", value.0);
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

#[test]
fn dialects_are_zero_sized_with_stable_names() {
  assert_eq!(size_of::<dialect::Postgres>(), 0);
  assert_eq!(size_of::<dialect::DuckDb>(), 0);
  assert_eq!(size_of::<dialect::ClickHouse>(), 0);
  assert_eq!(size_of::<dialect::Parquet>(), 0);
  assert_eq!(size_of::<dialect::Sqlite>(), 0);
  assert_eq!(size_of::<dialect::Memory>(), 0);

  assert_eq!(dialect::Postgres::NAME, "postgres");
  assert_eq!(dialect::DuckDb::NAME, "duckdb");
  assert_eq!(dialect::ClickHouse::NAME, "clickhouse");
  assert_eq!(dialect::Parquet::NAME, "parquet");
  assert_eq!(dialect::Sqlite::NAME, "sqlite");
  assert_eq!(dialect::Memory::NAME, "memory");
}

#[test]
fn const_schema_and_column_lookup() {
  const COLS: &[ColumnDef] = &[
    ColumnDef::new(ColumnName::new("trade_id"), ColumnType::U64),
    ColumnDef::new(ColumnName::new("price"), ColumnType::Decimal(PRICE_SPEC)),
    ColumnDef::new(ColumnName::new("note"), ColumnType::Utf8).with_nullable(true),
  ];
  const SCHEMA: RecordSchema = RecordSchema::new(TableName::new("trades"), COLS);

  let schema = SCHEMA;
  assert_eq!(schema.table(), "trades");
  assert_eq!(schema.columns().len(), 3);
  let price = schema.column("price").unwrap();
  assert_eq!(price.column_type(), ColumnType::Decimal(PRICE_SPEC));
  assert!(!price.is_nullable());
  assert!(schema.column("note").unwrap().is_nullable());
  assert!(schema.column("missing").is_none());
  assert_eq!(
    std::format!("{}", ColumnType::FixedBytes(16)),
    "fixed_bytes(16)"
  );
  assert_eq!(
    std::format!("{}", ColumnType::Decimal(PRICE_SPEC)),
    "decimal(38, 18)"
  );
}

#[test]
fn finish_enforces_writer_and_reader_completeness() {
  let col_a = ColumnName::new("a");
  let col_b = ColumnName::new("b");

  let mut incomplete_writer = MockWriter::<dialect::Memory>::new(2);
  incomplete_writer.write_u64(&col_a, 1).unwrap();
  assert_eq!(
    incomplete_writer.finish(),
    Err(MockCodecError::Incomplete(1, 2))
  );

  let mut writer = MockWriter::<dialect::Memory>::new(2);
  writer.write_u64(&col_a, 1).unwrap();
  writer.write_null(&col_b).unwrap();
  let row = writer.finish().unwrap();

  let mut incomplete_reader = MockReader::<dialect::Memory>::new(row.clone());
  assert_eq!(incomplete_reader.read_u64(&col_a).unwrap(), 1);
  assert_eq!(
    incomplete_reader.finish(),
    Err(MockCodecError::UnreadColumns(1))
  );

  let mut reader = MockReader::<dialect::Memory>::new(row);
  assert_eq!(reader.read_u64(&col_a).unwrap(), 1);
  assert_eq!(
    reader
      .read_nullable(&col_b, ColumnReader::read_u64)
      .unwrap(),
    None
  );
  reader.finish().unwrap();
}

#[test]
fn column_as_specializes_encoding_per_dialect_and_validates_fixed_bytes() {
  let price_col = ColumnName::new("price");
  let hash_col = ColumnName::new("hash");
  let opt_col = ColumnName::new("opt");

  // Parquet encodes FixedPrice as Decimal(38, 18).
  assert_eq!(
    <PriceCodec as ColumnAs<FixedPrice, dialect::Parquet>>::COLUMN_TYPE,
    ColumnType::Decimal(PRICE_SPEC)
  );
  let mut pq_writer = MockWriter::<dialect::Parquet>::new(3);
  PriceCodec::write_column(&FixedPrice(123_456), &price_col, &mut pq_writer).unwrap();
  Same::write_column(&[7u8; 4], &hash_col, &mut pq_writer).unwrap();
  <Option<Same> as ColumnAs<Option<u32>, dialect::Parquet>>::write_column(
    &Some(99),
    &opt_col,
    &mut pq_writer,
  )
  .unwrap();
  let pq_row = pq_writer.finish().unwrap();
  assert_eq!(
    pq_row.get("price"),
    Some(&MockCell::Decimal(123_456, PRICE_SPEC))
  );

  let mut pq_reader = MockReader::<dialect::Parquet>::new(pq_row);
  assert_eq!(
    PriceCodec::read_column(&price_col, &mut pq_reader).unwrap(),
    FixedPrice(123_456)
  );
  assert_eq!(
    <Same as ColumnAs<[u8; 4], dialect::Parquet>>::read_column(&hash_col, &mut pq_reader).unwrap(),
    [7u8; 4]
  );
  assert_eq!(
    <Option<Same> as ColumnAs<Option<u32>, dialect::Parquet>>::read_column(
      &opt_col,
      &mut pq_reader
    )
    .unwrap(),
    Some(99)
  );
  pq_reader.finish().unwrap();

  // SQLite encodes FixedPrice as UTF-8 text.
  assert_eq!(
    <PriceCodec as ColumnAs<FixedPrice, dialect::Sqlite>>::COLUMN_TYPE,
    ColumnType::Utf8
  );
  let mut sq_writer = MockWriter::<dialect::Sqlite>::new(1);
  PriceCodec::write_column(&FixedPrice(-999), &price_col, &mut sq_writer).unwrap();
  let sq_row = sq_writer.finish().unwrap();
  assert_eq!(
    sq_row.get("price"),
    Some(&MockCell::Str(String::from("-999")))
  );
  let mut sq_reader = MockReader::<dialect::Sqlite>::new(sq_row);
  assert_eq!(
    PriceCodec::read_column(&price_col, &mut sq_reader).unwrap(),
    FixedPrice(-999)
  );
  sq_reader.finish().unwrap();

  // Fixed-byte length mismatch reports invalid_value.
  let mut bad_bytes = BTreeMap::new();
  bad_bytes.insert(String::from("hash"), MockCell::Bytes(std::vec![1, 2]));
  let mut bad_reader = MockReader::<dialect::Memory>::new(bad_bytes);
  assert!(matches!(
    <Same as ColumnAs<[u8; 4], dialect::Memory>>::read_column(&hash_col, &mut bad_reader),
    Err(MockCodecError::InvalidValue(_, _))
  ));
}

#[test]
fn decimal_spec_validation() {
  assert_eq!(DecimalSpec::try_new(0, 0), None);
  let spec = DecimalSpec::try_new(38, 18).unwrap();
  assert_eq!(spec.precision(), 38);
  assert_eq!(spec.scale(), 18);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn same_adapter_supports_owned_string_and_bytes() {
  let text_col = ColumnName::new("symbol");
  let raw_col = ColumnName::new("raw");

  let mut writer = MockWriter::<dialect::Postgres>::new(2);
  Same::write_column(&String::from("BTC-USD"), &text_col, &mut writer).unwrap();
  Same::write_column(&std::vec![0xDE, 0xAD], &raw_col, &mut writer).unwrap();
  let row = writer.finish().unwrap();

  let mut reader = MockReader::<dialect::Postgres>::new(row);
  let symbol: String = Same::read_column(&text_col, &mut reader).unwrap();
  let raw: Vec<u8> = Same::read_column(&raw_col, &mut reader).unwrap();
  reader.finish().unwrap();

  assert_eq!(symbol, "BTC-USD");
  assert_eq!(raw, std::vec![0xDE, 0xAD]);
}

#[cfg(feature = "serde")]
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

#[cfg(feature = "serde")]
#[test]
fn serde_roundtrips_for_column_types_and_decimal_spec() {
  let types = [
    ColumnType::Bool,
    ColumnType::I64,
    ColumnType::U128,
    ColumnType::Utf8,
    ColumnType::FixedBytes(32),
    ColumnType::Timestamp,
    ColumnType::Date,
    ColumnType::DateTime,
    ColumnType::Decimal(PRICE_SPEC),
  ];
  for ty in types {
    let json = serde_json::to_string(&ty).unwrap();
    let decoded: ColumnType = from_json(&json).unwrap();
    assert_eq!(decoded, ty);
  }

  // Precision 0 is rejected during deserialization.
  assert!(from_json::<DecimalSpec>("{\"precision\":0,\"scale\":2}").is_err());
}

#[cfg(all(feature = "serde", any(feature = "std", feature = "alloc")))]
#[test]
fn serde_roundtrip_for_record_schema() {
  const COLS: &[ColumnDef] = &[
    ColumnDef::new(ColumnName::new("id"), ColumnType::U64),
    ColumnDef::new(ColumnName::new("symbol"), ColumnType::Utf8).with_nullable(true),
  ];
  let schema = RecordSchema::new(TableName::new("instruments"), COLS);
  let json = serde_json::to_string(&schema).unwrap();
  let decoded: RecordSchema = from_json(&json).unwrap();
  assert_eq!(decoded, schema);
}
