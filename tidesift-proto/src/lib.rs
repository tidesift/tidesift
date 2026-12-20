#![doc = include_str!("../README.md")]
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

pub mod id;
pub mod name;
pub mod source;
pub mod time;

pub use id::{ClonePolicy, CloneStorage, IdCow, Identifiable};
pub use name::{ColumnName, FieldName, InvalidByte, InvalidNameError, PipelineName, TableName};
#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
pub use source::{AsyncCompositeError, AsyncCompositeItem, AsyncMarketSource, AsyncSourcePoll};
pub use source::{
  Checkpoint, CompositeError, CompositeItem, CompositeSource, ContinuityEvent, GapInfo, GapReason,
  MarketSource, SourceItem, SourcePoll, VenueBranch,
};
pub use time::{EventEnvelope, SignedDuration, Span, Timestamp};
