use super::*;

#[test]
fn dual_time_axes_and_deterministic_key_exclude_received_at() {
  let exchange_ts = Timestamp::from_millisecond(1_700_000_000_000).unwrap();
  let recv_a = Timestamp::from_millisecond(1_700_000_000_015).unwrap();
  let recv_b = Timestamp::from_millisecond(1_700_000_000_950).unwrap();

  let env_a = EventEnvelope::new(Some(exchange_ts), recv_a, 10u64, "fill");
  let env_b = EventEnvelope::new(Some(exchange_ts), recv_b, 10u64, "fill");

  assert_ne!(env_a.received_at(), env_b.received_at());
  assert_eq!(env_a.deterministic_key(), env_b.deterministic_key());
  assert_eq!(env_a.exchange_timestamp(), Some(exchange_ts));
  assert_eq!(*env_a.checkpoint(), 10u64);
  assert_eq!(*env_a.payload(), "fill");
  assert_eq!(
    env_a.ingest_latency(),
    Some(SignedDuration::from_millis(15))
  );
  assert_eq!(
    env_b.ingest_latency(),
    Some(SignedDuration::from_millis(950))
  );
}

#[test]
fn negative_clock_skew_and_missing_exchange_timestamp() {
  let exchange_ts = Timestamp::from_millisecond(1_700_000_000_100).unwrap();
  let earlier_recv = Timestamp::from_millisecond(1_700_000_000_090).unwrap();
  let skewed = EventEnvelope::new(Some(exchange_ts), earlier_recv, 1u64, 7u32);
  assert_eq!(
    skewed.ingest_latency(),
    Some(SignedDuration::from_millis(-10))
  );

  let no_exchange = EventEnvelope::new(None, earlier_recv, 2u64, 8u32);
  assert_eq!(no_exchange.exchange_timestamp(), None);
  assert_eq!(no_exchange.ingest_latency(), None);
}

#[test]
fn transformations_and_into_parts() {
  let ts = Timestamp::UNIX_EPOCH;
  let mut env = EventEnvelope::new(Some(ts), ts, 5u64, 10i32);
  *env.payload_mut() += 5;
  assert_eq!(*env.payload(), 15);

  let mapped = env.map_payload(|v| v * 2).map_checkpoint(|c| c + 1);
  assert_eq!(mapped.into_parts(), (Some(ts), ts, 6u64, 30i32));

  let env2 = EventEnvelope::new(None, ts, 9u64, 42u8);
  assert_eq!(env2.into_payload(), 42u8);
}

#[cfg(feature = "serde")]
#[test]
fn serde_roundtrip_and_missing_optional_exchange_timestamp() {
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

  let exchange_ts = Timestamp::from_millisecond(1_700_000_000_123).unwrap();
  let received_at = Timestamp::from_millisecond(1_700_000_000_456).unwrap();
  let envelope = EventEnvelope::new(Some(exchange_ts), received_at, 42u64, 99i32);

  let json = serde_json::to_string(&envelope).unwrap();
  let decoded: EventEnvelope<u64, i32> = from_json(&json).unwrap();
  assert_eq!(decoded, envelope);

  // Omitted `exchange_timestamp` decodes as `None`; unknown fields are ignored.
  let without_exchange = std::format!(
    "{{\"received_at\":\"{received_at}\",\"checkpoint\":7,\"payload\":11,\"extra\":true}}"
  );
  let decoded_none: EventEnvelope<u64, i32> = from_json(&without_exchange).unwrap();
  assert_eq!(
    decoded_none,
    EventEnvelope::new(None, received_at, 7u64, 11i32)
  );

  // Duplicate `exchange_timestamp` (even null) is rejected.
  let dup = std::format!(
    "{{\"exchange_timestamp\":null,\"exchange_timestamp\":null,\"received_at\":\"{received_at}\",\"checkpoint\":1,\"payload\":2}}"
  );
  assert!(from_json::<EventEnvelope<u64, i32>>(&dup).is_err());

  // Missing required `received_at` is rejected.
  assert!(from_json::<EventEnvelope<u64, i32>>("{\"checkpoint\":1,\"payload\":2}").is_err());
}
