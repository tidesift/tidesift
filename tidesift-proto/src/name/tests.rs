use core::borrow::Borrow;
use std::collections::BTreeMap;

use super::*;

const TRADES: TableName = TableName::new("trades");
const EXCHANGE_TS: ColumnName = ColumnName::new("exchange_ts_ns");
const FIELD_PRICE: FieldName = FieldName::new("price");
const PIPELINE: PipelineName = PipelineName::new("hyperliquid-trades_v1");

#[test]
fn const_valid_identifiers_and_accessors() {
  assert_eq!(TRADES.as_str(), "trades");
  assert_eq!(TRADES.as_ref(), "trades");
  assert_eq!(Borrow::<str>::borrow(&TRADES), "trades");
  assert_eq!(TRADES, "trades");
  assert_eq!("trades", TRADES);
  assert_eq!(std::format!("{TRADES}"), "trades");
  assert_eq!(std::format!("{TRADES:?}"), "TableName(\"trades\")");

  assert_eq!(EXCHANGE_TS, "exchange_ts_ns");
  assert_eq!(FIELD_PRICE, "price");
  assert_eq!(PIPELINE, "hyperliquid-trades_v1");
}

#[test]
fn const_fallible_validation_rejects_invalid_names() {
  assert_eq!(TableName::try_from_static(""), Err(InvalidNameError::Empty));
  assert_eq!(
    TableName::try_from_static("1trades"),
    Err(InvalidNameError::InvalidStart(b'1'))
  );
  assert_eq!(
    TableName::try_from_static("trade-list"),
    Err(InvalidNameError::InvalidByte(InvalidByte {
      index: 5,
      byte: b'-',
    }))
  );
  assert_eq!(
    ColumnName::try_from_static("a.b"),
    Err(InvalidNameError::InvalidByte(InvalidByte {
      index: 1,
      byte: b'.',
    }))
  );
  assert_eq!(
    FieldName::try_from_static("bad space"),
    Err(InvalidNameError::InvalidByte(InvalidByte {
      index: 3,
      byte: b' ',
    }))
  );
  assert_eq!(
    PipelineName::try_from_static("-leading-dash"),
    Err(InvalidNameError::InvalidStart(b'-'))
  );
  assert_eq!(
    PipelineName::try_from_static("a/b"),
    Err(InvalidNameError::InvalidByte(InvalidByte {
      index: 1,
      byte: b'/',
    }))
  );
  assert_eq!(
    PipelineName::try_from_static("ok_pipe-1").unwrap().as_str(),
    "ok_pipe-1"
  );
  assert_eq!(
    TableName::try_from("_private_table").unwrap(),
    "_private_table"
  );
}

#[test]
fn invalid_name_error_display_and_accessors() {
  let err = TableName::try_from_static("a!b").unwrap_err();
  assert_eq!(
    std::format!("{err}"),
    "identifier contains invalid byte 0x21 at index 1"
  );
  if let InvalidNameError::InvalidByte(info) = err {
    assert_eq!(info.index(), 1);
    assert_eq!(info.byte(), b'!');
  } else {
    panic!("expected InvalidByte");
  }

  assert_eq!(
    std::format!("{}", InvalidNameError::Empty),
    "identifier must not be empty"
  );
  assert_eq!(
    std::format!("{}", InvalidNameError::InvalidStart(b'9')),
    "identifier starts with invalid byte 0x39"
  );
}

#[test]
fn ordering_and_map_lookup_by_str() {
  let mut map = BTreeMap::new();
  map.insert(ColumnName::new("z_col"), 2);
  map.insert(ColumnName::new("a_col"), 1);

  assert_eq!(map.get("a_col"), Some(&1));
  assert_eq!(map.get("z_col"), Some(&2));
  assert!(ColumnName::new("a_col") < ColumnName::new("z_col"));
}

#[test]
#[should_panic(expected = "invalid table name")]
fn new_panics_on_invalid_input() {
  let _ = TableName::new("bad;drop");
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn owned_and_from_str_construction() {
  let parsed: TableName = "funding_and_oi".parse().unwrap();
  assert_eq!(parsed, "funding_and_oi");

  let owned = ColumnName::try_from(std::string::String::from("open_interest_usd")).unwrap();
  assert_eq!(owned, "open_interest_usd");

  let field = FieldName::try_from_str("exchangeTimestamp").unwrap();
  assert_eq!(field, "exchangeTimestamp");

  assert_eq!(
    PipelineName::try_from_str("bad.pipe"),
    Err(InvalidNameError::InvalidByte(InvalidByte {
      index: 3,
      byte: b'.',
    }))
  );
}

#[cfg(feature = "serde")]
#[test]
fn serde_serialize_works_in_all_tiers() {
  let json = serde_json::to_string(&TRADES).unwrap();
  assert_eq!(json, "\"trades\"");
  let pipe_json = serde_json::to_string(&PIPELINE).unwrap();
  assert_eq!(pipe_json, "\"hyperliquid-trades_v1\"");
}

#[cfg(all(feature = "serde", any(feature = "std", feature = "alloc")))]
#[test]
fn serde_deserialize_validates_identifiers() {
  fn from_json<T: serde::de::DeserializeOwned>(input: &str) -> serde_json::Result<T> {
    #[cfg(miri)]
    {
      // `serde_json::SliceRead` calls `memchr`'s SWAR fallback on non-SIMD targets, which
      // triggers a known false positive under `-Zmiri-symbolic-alignment-check`.
      serde_json::from_reader(input.as_bytes())
    }
    #[cfg(not(miri))]
    {
      serde_json::from_str(input)
    }
  }

  let table: TableName = from_json("\"l2_book_deltas\"").unwrap();
  assert_eq!(table, "l2_book_deltas");

  let pipeline: PipelineName = from_json("\"hl-l2-v1\"").unwrap();
  assert_eq!(pipeline, "hl-l2-v1");

  // Escaped string exercises owned string decoding in serde_json.
  let escaped: ColumnName = from_json("\"col\\u005Fname\"").unwrap();
  assert_eq!(escaped, "col_name");

  assert!(from_json::<TableName>("\"\"").is_err());
  assert!(from_json::<TableName>("\"1bad\"").is_err());
  assert!(from_json::<TableName>("\"bad-table\"").is_err());
  assert!(from_json::<ColumnName>("\"drop;table\"").is_err());
  assert!(from_json::<FieldName>("\"a.b\"").is_err());
  assert!(from_json::<PipelineName>("\"-bad\"").is_err());
}
