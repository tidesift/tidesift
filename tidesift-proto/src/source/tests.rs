use std::collections::VecDeque;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct VenueACheckpoint {
  epoch: u32,
  seq: u64,
}

impl Checkpoint for VenueACheckpoint {}

struct MockSource<C, E> {
  items: VecDeque<Result<SourceItem<C, E>, &'static str>>,
  filter: Option<&'static str>,
  last_seek: Option<C>,
}

impl<C, E> MockSource<C, E> {
  fn new(items: impl IntoIterator<Item = Result<SourceItem<C, E>, &'static str>>) -> Self {
    Self {
      items: items.into_iter().collect(),
      filter: None,
      last_seek: None,
    }
  }
}

impl<C: Checkpoint, E> MarketSource for MockSource<C, E> {
  type Checkpoint = C;
  type Event = E;
  type Filter = &'static str;
  type Error = &'static str;

  fn set_filter(&mut self, filter: Self::Filter) -> Result<(), Self::Error> {
    self.filter = Some(filter);
    Ok(())
  }

  fn seek(&mut self, checkpoint: Option<&Self::Checkpoint>) -> Result<(), Self::Error> {
    self.last_seek = checkpoint.cloned();
    Ok(())
  }

  fn next_item(&mut self) -> NextItem<C, E, Self::Error> {
    match self.items.pop_front() {
      Some(Ok(item)) => Ok(Some(item)),
      Some(Err(err)) => Err(err),
      None => Ok(None),
    }
  }
}

#[test]
fn continuity_and_gap_info_accessors() {
  let from = Timestamp::from_second(1_700_000_000).unwrap();
  let to = Timestamp::from_second(1_700_000_005).unwrap();
  let gap = GapInfo::new(GapReason::SequenceGap)
    .with_from_timestamp(from)
    .with_to_timestamp(to)
    .with_missed_count(3);

  assert_eq!(gap.reason(), GapReason::SequenceGap);
  assert_eq!(gap.reason().as_str(), "sequence_gap");
  assert_eq!(std::format!("{}", gap.reason()), "sequence_gap");
  assert_eq!(gap.from_timestamp(), Some(from));
  assert_eq!(gap.to_timestamp(), Some(to));
  assert_eq!(gap.missed_count(), Some(3));

  let reset: ContinuityEvent<u64> = ContinuityEvent::EpochReset;
  assert!(reset.is_epoch_reset());
  assert!(reset.as_gap().is_none());

  let gap_ev: ContinuityEvent<u64> = ContinuityEvent::Gap(gap);
  assert!(gap_ev.is_gap());
  assert_eq!(gap_ev.as_gap(), Some(&gap));

  let resync: ContinuityEvent<u64> = ContinuityEvent::SnapshotResync;
  assert!(resync.is_snapshot_resync());

  let rollback = ContinuityEvent::Rollback(42u64);
  assert!(rollback.is_rollback());
  assert_eq!(rollback.as_rollback(), Some(&42u64));
  assert_eq!(rollback.map_checkpoint(|c| c * 2).into_rollback(), Some(84));
}

#[test]
fn composite_source_preserves_independent_checkpoints_and_continuity() {
  let ts1 = Timestamp::from_millisecond(1_700_000_001_000).unwrap();
  let ts2 = Timestamp::from_millisecond(1_700_000_002_000).unwrap();

  let cp_a1 = VenueACheckpoint { epoch: 1, seq: 100 };
  let cp_a2 = VenueACheckpoint { epoch: 1, seq: 101 };

  let venue_a = MockSource::new([
    Ok(SourceItem::Event(EventEnvelope::new(
      Some(ts1),
      ts1,
      cp_a1,
      "A:trade",
    ))),
    Ok(SourceItem::Continuity(ContinuityEvent::Rollback(cp_a1))),
    Ok(SourceItem::Event(EventEnvelope::new(
      Some(ts2),
      ts2,
      cp_a2,
      "A:trade2",
    ))),
  ]);

  let venue_b = MockSource::new([
    Ok(SourceItem::Continuity(ContinuityEvent::Gap(
      GapInfo::new(GapReason::Reconnect).with_missed_count(2),
    ))),
    Ok(SourceItem::Event(EventEnvelope::new(
      Some(ts1),
      ts2,
      (7u64, 1u64),
      999u32,
    ))),
  ]);

  let mut composite = CompositeSource::new(venue_a, venue_b);
  composite.set_left_filter("BTC-PERP").unwrap();
  composite.set_right_filter("ETH-PERP").unwrap();
  composite
    .seek_both(Some(&cp_a1), Some(&(7u64, 0u64)))
    .unwrap();

  assert_eq!(composite.left().filter, Some("BTC-PERP"));
  assert_eq!(composite.right().filter, Some("ETH-PERP"));
  assert_eq!(composite.left().last_seek, Some(cp_a1));
  assert_eq!(composite.right().last_seek, Some((7u64, 0u64)));

  // Fair round-robin alternates Left -> Right -> Left -> Right -> Left -> None.
  let item1 = composite.next_item().unwrap().unwrap();
  assert!(item1.is_left());
  assert_eq!(
    *item1.as_left().unwrap().as_event().unwrap().checkpoint(),
    cp_a1
  );

  let item2 = composite.next_item().unwrap().unwrap();
  assert!(item2.is_right());
  assert_eq!(
    item2
      .as_right()
      .unwrap()
      .as_continuity()
      .unwrap()
      .as_gap()
      .unwrap()
      .reason(),
    GapReason::Reconnect
  );

  let item3 = composite.next_item().unwrap().unwrap();
  assert_eq!(
    item3.into_left().unwrap().into_continuity().unwrap(),
    ContinuityEvent::Rollback(cp_a1)
  );

  let item4 = composite.next_item().unwrap().unwrap();
  assert_eq!(
    *item4
      .into_right()
      .unwrap()
      .into_event()
      .unwrap()
      .checkpoint(),
    (7u64, 1u64)
  );

  let item5 = composite.next_item().unwrap().unwrap();
  assert_eq!(
    *item5.into_left().unwrap().into_event().unwrap().payload(),
    "A:trade2"
  );

  assert!(composite.next_item().unwrap().is_none());
}

#[test]
fn composite_source_supports_three_nested_venues() {
  let ts = Timestamp::UNIX_EPOCH;
  let s1 = MockSource::new([Ok(SourceItem::Event(EventEnvelope::new(
    Some(ts),
    ts,
    1u64,
    'a',
  )))]);
  let s2 = MockSource::new([Ok(SourceItem::<u32, ()>::Continuity(
    ContinuityEvent::SnapshotResync,
  ))]);
  let s3 = MockSource::new([Ok(SourceItem::Event(EventEnvelope::new(
    None,
    ts,
    (1u16, 2u64),
    "third",
  )))]);

  let mut trio = CompositeSource::new(s1, s2).join(s3);
  let mut seen = 0usize;
  while let Some(_item) = trio.next_item().unwrap() {
    seen += 1;
  }
  assert_eq!(seen, 3);
}

#[cfg(feature = "async")]
mod async_tests {
  use core::{
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
  };
  use std::collections::VecDeque;

  use super::*;

  struct DelayedAsyncSource<C, E> {
    pending_polls_per_item: usize,
    items: VecDeque<Result<SourceItem<C, E>, &'static str>>,
    last_seek: Option<C>,
  }

  impl<C, E> DelayedAsyncSource<C, E> {
    fn new(
      pending_polls_per_item: usize,
      items: impl IntoIterator<Item = Result<SourceItem<C, E>, &'static str>>,
    ) -> Self {
      Self {
        pending_polls_per_item,
        items: items.into_iter().collect(),
        last_seek: None,
      }
    }
  }

  impl<C: Checkpoint, E> AsyncMarketSource for DelayedAsyncSource<C, E> {
    type Checkpoint = C;
    type Event = E;
    type Filter = &'static str;
    type Error = &'static str;

    fn set_filter(
      &mut self,
      _filter: Self::Filter,
    ) -> impl Future<Output = Result<(), Self::Error>> {
      core::future::ready(Ok(()))
    }

    fn seek(
      &mut self,
      checkpoint: Option<&Self::Checkpoint>,
    ) -> impl Future<Output = Result<(), Self::Error>> {
      self.last_seek = checkpoint.cloned();
      core::future::ready(Ok(()))
    }

    fn next_item(&mut self) -> impl Future<Output = NextItem<C, E, Self::Error>> {
      let mut remaining_pending = self.pending_polls_per_item;
      core::future::poll_fn(move |_cx| {
        if remaining_pending > 0 {
          remaining_pending -= 1;
          return Poll::Pending;
        }
        match self.items.pop_front() {
          Some(Ok(item)) => Poll::Ready(Ok(Some(item))),
          Some(Err(err)) => Poll::Ready(Err(err)),
          None => Poll::Ready(Ok(None)),
        }
      })
    }
  }

  fn drive<F: Future>(future: F) -> F::Output {
    let mut fut = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
      if let Poll::Ready(output) = fut.as_mut().poll(&mut cx) {
        return output;
      }
    }
  }

  #[test]
  fn async_composite_does_not_stall_ready_venue_behind_pending_sibling() {
    let ts = Timestamp::UNIX_EPOCH;
    let slow_left = DelayedAsyncSource::new(
      2,
      [Ok(SourceItem::Event(EventEnvelope::new(
        Some(ts),
        ts,
        10u64,
        "slow",
      )))],
    );
    let fast_right = DelayedAsyncSource::new(
      0,
      [Ok(SourceItem::Event(EventEnvelope::new(
        Some(ts),
        ts,
        20u32,
        "fast",
      )))],
    );

    let mut composite = CompositeSource::new(slow_left, fast_right);
    drive(composite.seek_both_async(Some(&1u64), Some(&2u32))).unwrap();
    assert_eq!(composite.left().last_seek, Some(1u64));
    assert_eq!(composite.right().last_seek, Some(2u32));

    // Even though left has initial priority, it returns Pending on the first poll so fast_right
    // resolves immediately on the very first poll!
    let first = {
      let mut fut = pin!(composite.next_item_async());
      let mut cx = Context::from_waker(Waker::noop());
      match fut.as_mut().poll(&mut cx) {
        Poll::Ready(res) => res.unwrap().unwrap(),
        Poll::Pending => panic!("fast_right should resolve on the first poll"),
      }
    };
    assert_eq!(
      *first.into_right().unwrap().into_event().unwrap().payload(),
      "fast"
    );

    // Next call drives slow_left to completion while fast_right has ended (`Ok(None)`).
    let second = drive(composite.next_item_async()).unwrap().unwrap();
    assert_eq!(
      *second.into_left().unwrap().into_event().unwrap().payload(),
      "slow"
    );

    assert!(drive(composite.next_item_async()).unwrap().is_none());
  }
}

#[cfg(feature = "serde")]
#[test]
fn serde_roundtrips_for_continuity_and_source_items() {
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

  let ts = Timestamp::from_second(1_700_000_000).unwrap();
  let gap = GapInfo::new(GapReason::BufferOverflow)
    .with_from_timestamp(ts)
    .with_missed_count(12);

  let items = [
    SourceItem::<u64, i32>::Event(EventEnvelope::new(Some(ts), ts, 1, 77)),
    SourceItem::Continuity(ContinuityEvent::EpochReset),
    SourceItem::Continuity(ContinuityEvent::Gap(gap)),
    SourceItem::Continuity(ContinuityEvent::SnapshotResync),
    SourceItem::Continuity(ContinuityEvent::Rollback(42)),
  ];

  for item in items {
    let json = serde_json::to_string(&item).unwrap();
    let decoded: SourceItem<u64, i32> = from_json(&json).unwrap();
    assert_eq!(decoded, item);
  }

  let branch: VenueBranch<u64, i32> = VenueBranch::Right(-5);
  let json = serde_json::to_string(&branch).unwrap();
  let decoded: VenueBranch<u64, i32> = from_json(&json).unwrap();
  assert_eq!(decoded, branch);
}
