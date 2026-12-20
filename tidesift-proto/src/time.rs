//! Time types re-exported from `jiff` and the dual-axis [`EventEnvelope`].
//!
//! Market events carry two strictly separated time axes:
//!
//! 1. `exchange_timestamp`: the venue matching or publication time (`Option<Timestamp>`), which
//!    may participate in deterministic cross-replica ordering and time partitioning.
//! 2. `received_at`: the local ingestion clock (`Timestamp`), used for latency telemetry and SLA
//!    observability. `received_at` must **never** enter deterministic ordering keys.

pub use jiff::{self, SignedDuration, Span, Timestamp, civil};

/// Envelope pairing a market event payload with its dual timestamps and stream checkpoint.
///
/// `EventEnvelope` intentionally does **not** implement `PartialOrd` or `Ord`, preventing local
/// `received_at` timestamps from silently leaking into deterministic sort keys. Call
/// [`Self::deterministic_key`] when an ordering key over `(exchange_timestamp, checkpoint)` is
/// required.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EventEnvelope<C, E> {
  exchange_timestamp: Option<Timestamp>,
  received_at: Timestamp,
  checkpoint: C,
  payload: E,
}

impl<C, E> EventEnvelope<C, E> {
  /// Creates a new event envelope with explicit exchange time, receive time, checkpoint, and
  /// payload.
  #[inline]
  pub const fn new(
    exchange_timestamp: Option<Timestamp>,
    received_at: Timestamp,
    checkpoint: C,
    payload: E,
  ) -> Self {
    Self {
      exchange_timestamp,
      received_at,
      checkpoint,
      payload,
    }
  }

  /// Returns the venue-provided event timestamp, if present.
  #[inline]
  pub const fn exchange_timestamp(&self) -> Option<Timestamp> {
    self.exchange_timestamp
  }

  /// Returns the local ingestion timestamp recorded when this event was received.
  ///
  /// This timestamp is for latency observability only and must never be used in deterministic
  /// ordering keys.
  #[inline]
  pub const fn received_at(&self) -> Timestamp {
    self.received_at
  }

  /// Returns a shared reference to the monotonic stream checkpoint for this event.
  #[inline]
  pub const fn checkpoint(&self) -> &C {
    &self.checkpoint
  }

  /// Returns a shared reference to the inner event payload.
  #[inline]
  pub const fn payload(&self) -> &E {
    &self.payload
  }

  /// Returns a mutable reference to the inner event payload.
  #[inline]
  pub const fn payload_mut(&mut self) -> &mut E {
    &mut self.payload
  }

  /// Consumes the envelope and returns its inner event payload.
  #[inline]
  pub fn into_payload(self) -> E {
    self.payload
  }

  /// Consumes the envelope and returns all four components as
  /// `(exchange_timestamp, received_at, checkpoint, payload)`.
  #[inline]
  pub fn into_parts(self) -> (Option<Timestamp>, Timestamp, C, E) {
    (
      self.exchange_timestamp,
      self.received_at,
      self.checkpoint,
      self.payload,
    )
  }

  /// Transforms the inner payload while preserving both timestamps and the checkpoint.
  #[inline]
  pub fn map_payload<U>(self, f: impl FnOnce(E) -> U) -> EventEnvelope<C, U> {
    EventEnvelope {
      exchange_timestamp: self.exchange_timestamp,
      received_at: self.received_at,
      checkpoint: self.checkpoint,
      payload: f(self.payload),
    }
  }

  /// Transforms the checkpoint while preserving both timestamps and the payload.
  #[inline]
  pub fn map_checkpoint<C2>(self, f: impl FnOnce(C) -> C2) -> EventEnvelope<C2, E> {
    EventEnvelope {
      exchange_timestamp: self.exchange_timestamp,
      received_at: self.received_at,
      checkpoint: f(self.checkpoint),
      payload: self.payload,
    }
  }

  /// Returns the deterministic ordering key `(exchange_timestamp, checkpoint)`.
  ///
  /// `received_at` is intentionally excluded so replicas observing different local clocks agree
  /// on ordering.
  #[inline]
  pub const fn deterministic_key(&self) -> (Option<Timestamp>, &C) {
    (self.exchange_timestamp, &self.checkpoint)
  }

  /// Computes signed ingestion latency (`received_at - exchange_timestamp`), if an exchange
  /// timestamp is present.
  ///
  /// Returns a negative [`SignedDuration`] when the local clock lags behind the venue clock.
  #[inline]
  pub fn ingest_latency(&self) -> Option<SignedDuration> {
    self
      .exchange_timestamp
      .map(|exchange_ts| self.received_at.duration_since(exchange_ts))
  }
}

#[cfg(feature = "serde")]
mod serde_impls {
  use core::{fmt, marker::PhantomData};

  use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, IgnoredAny, MapAccess, SeqAccess, Visitor},
    ser::SerializeStruct,
  };

  use super::{EventEnvelope, Timestamp};

  const FIELDS: &[&str] = &["exchange_timestamp", "received_at", "checkpoint", "payload"];

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl<C: Serialize, E: Serialize> Serialize for EventEnvelope<C, E> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      let mut state = serializer.serialize_struct("EventEnvelope", FIELDS.len())?;
      state.serialize_field("exchange_timestamp", &self.exchange_timestamp)?;
      state.serialize_field("received_at", &self.received_at)?;
      state.serialize_field("checkpoint", &self.checkpoint)?;
      state.serialize_field("payload", &self.payload)?;
      state.end()
    }
  }

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl<'de, C: Deserialize<'de>, E: Deserialize<'de>> Deserialize<'de> for EventEnvelope<C, E> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      enum Field {
        ExchangeTimestamp,
        ReceivedAt,
        Checkpoint,
        Payload,
        Ignore,
      }

      impl<'de> Deserialize<'de> for Field {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
          struct FieldVisitor;

          impl Visitor<'_> for FieldVisitor {
            type Value = Field;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
              formatter
                .write_str("one of `exchange_timestamp`, `received_at`, `checkpoint`, or `payload`")
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
              match value {
                0 => Ok(Field::ExchangeTimestamp),
                1 => Ok(Field::ReceivedAt),
                2 => Ok(Field::Checkpoint),
                3 => Ok(Field::Payload),
                _ => Ok(Field::Ignore),
              }
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
              match value {
                "exchange_timestamp" => Ok(Field::ExchangeTimestamp),
                "received_at" => Ok(Field::ReceivedAt),
                "checkpoint" => Ok(Field::Checkpoint),
                "payload" => Ok(Field::Payload),
                _ => Ok(Field::Ignore),
              }
            }

            fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
              match value {
                b"exchange_timestamp" => Ok(Field::ExchangeTimestamp),
                b"received_at" => Ok(Field::ReceivedAt),
                b"checkpoint" => Ok(Field::Checkpoint),
                b"payload" => Ok(Field::Payload),
                _ => Ok(Field::Ignore),
              }
            }
          }

          deserializer.deserialize_identifier(FieldVisitor)
        }
      }

      struct EnvelopeVisitor<C, E>(PhantomData<(C, E)>);

      impl<'de, C: Deserialize<'de>, E: Deserialize<'de>> Visitor<'de> for EnvelopeVisitor<C, E> {
        type Value = EventEnvelope<C, E>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
          formatter.write_str("struct EventEnvelope")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
          let exchange_timestamp = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(0, &self))?;
          let received_at = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(1, &self))?;
          let checkpoint = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(2, &self))?;
          let payload = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(3, &self))?;
          Ok(EventEnvelope::new(
            exchange_timestamp,
            received_at,
            checkpoint,
            payload,
          ))
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
          let mut exchange_timestamp: Option<Option<Timestamp>> = None;
          let mut received_at: Option<Timestamp> = None;
          let mut checkpoint: Option<C> = None;
          let mut payload: Option<E> = None;

          while let Some(key) = map.next_key::<Field>()? {
            match key {
              Field::ExchangeTimestamp => {
                if exchange_timestamp.is_some() {
                  return Err(de::Error::duplicate_field("exchange_timestamp"));
                }
                exchange_timestamp = Some(map.next_value()?);
              }
              Field::ReceivedAt => {
                if received_at.is_some() {
                  return Err(de::Error::duplicate_field("received_at"));
                }
                received_at = Some(map.next_value()?);
              }
              Field::Checkpoint => {
                if checkpoint.is_some() {
                  return Err(de::Error::duplicate_field("checkpoint"));
                }
                checkpoint = Some(map.next_value()?);
              }
              Field::Payload => {
                if payload.is_some() {
                  return Err(de::Error::duplicate_field("payload"));
                }
                payload = Some(map.next_value()?);
              }
              Field::Ignore => {
                let _ = map.next_value::<IgnoredAny>()?;
              }
            }
          }

          let exchange_timestamp = exchange_timestamp.flatten();
          let received_at = received_at.ok_or_else(|| de::Error::missing_field("received_at"))?;
          let checkpoint = checkpoint.ok_or_else(|| de::Error::missing_field("checkpoint"))?;
          let payload = payload.ok_or_else(|| de::Error::missing_field("payload"))?;

          Ok(EventEnvelope::new(
            exchange_timestamp,
            received_at,
            checkpoint,
            payload,
          ))
        }
      }

      deserializer.deserialize_struct("EventEnvelope", FIELDS, EnvelopeVisitor(PhantomData))
    }
  }
}

#[cfg(test)]
mod tests;
