#![doc = include_str!("../README.md")]
#![doc(
  html_logo_url = "https://raw.githubusercontent.com/tidesift/tidesift/main/art/logo-slate.png"
)]
#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(docsrs, allow(unused_attributes))]
#![deny(missing_docs)]

#[cfg(all(not(feature = "std"), not(test), feature = "alloc"))]
extern crate alloc as std;

#[cfg(any(feature = "std", test))]
extern crate std;

pub use cower;
pub use jiff;

pub mod codec;
pub mod columnar;
pub mod id;
pub mod name;
pub mod record;
pub mod source;
pub mod time;

pub use codec::{
  ColumnAs, ColumnDef, ColumnReader, ColumnType, ColumnWriter, DecimalSpec, NonNullColumnAs,
  RecordSchema, RowCodec, Same, dialect,
};
pub use columnar::{ColumnBatch, ColumnBatchCodec, Columnar};
pub use id::{ClonePolicy, CloneStorage, IdCow, Identifiable};
pub use name::{ColumnName, FieldName, InvalidByte, InvalidNameError, PipelineName, TableName};
pub use record::{Record, Timestamped};
pub use source::{
  ArrayError, ArrayItem, ArraySource, Checkpoint, CompositeError, CompositeItem, CompositeSource,
  ContinuityEvent, GapInfo, GapReason, Indexed, MarketSource, NextItem, SourceItem, SourcePoll,
  VenueBranch,
};
#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
pub use source::{
  AsyncArrayError, AsyncArrayItem, AsyncCompositeError, AsyncCompositeItem, AsyncMarketSource,
  AsyncSourcePoll,
};
pub use time::{EventEnvelope, SignedDuration, Span, Timestamp};
