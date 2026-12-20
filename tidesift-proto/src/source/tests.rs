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
  trio.set_right_filter("SOL-PERP").unwrap();
  trio.seek_right(Some(&(1u16, 0u64))).unwrap();
  assert_eq!(trio.right().filter, Some("SOL-PERP"));
  assert_eq!(trio.right().last_seek, Some((1u16, 0u64)));
  let mut seen = 0usize;
  while let Some(_item) = trio.next_item().unwrap() {
    seen += 1;
  }
  assert_eq!(seen, 3);

  let mut right_nested = CompositeSource::new(
    MockSource::<u64, u8>::new([]),
    CompositeSource::new(
      MockSource::<u32, u8>::new([]),
      MockSource::<u16, u8>::new([]),
    ),
  );
  right_nested.set_left_filter("BTC-PERP").unwrap();
  right_nested.seek_left(Some(&42u64)).unwrap();
  assert_eq!(right_nested.left().filter, Some("BTC-PERP"));
  assert_eq!(right_nested.left().last_seek, Some(42u64));
}

#[test]
fn composite_source_chained_joins_give_linear_round_robin_fairness() {
  let ts = Timestamp::UNIX_EPOCH;
  let make_venue = |id: u8| {
    MockSource::new(
      [0u64, 1, 2]
        .into_iter()
        .map(move |seq| Ok(SourceItem::Event(EventEnvelope::new(Some(ts), ts, seq, id)))),
    )
  };

  let mut chain = CompositeSource::new(make_venue(0), make_venue(1))
    .join(make_venue(2))
    .join(make_venue(3))
    .join(make_venue(4))
    .join(make_venue(5))
    .join(make_venue(6))
    .join(make_venue(7));

  let mut order = std::vec::Vec::new();
  while let Some(branch) = chain.next_item().unwrap() {
    let id = match branch {
      VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
      VenueBranch::Left(b) => match b {
        VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
        VenueBranch::Left(b) => match b {
          VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
          VenueBranch::Left(b) => match b {
            VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
            VenueBranch::Left(b) => match b {
              VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
              VenueBranch::Left(b) => match b {
                VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
                VenueBranch::Left(VenueBranch::Left(item)) => *item.into_event().unwrap().payload(),
                VenueBranch::Left(VenueBranch::Right(item)) => {
                  *item.into_event().unwrap().payload()
                }
              },
            },
          },
        },
      },
    };
    order.push(id);
  }

  assert_eq!(
    order,
    std::vec![
      0, 1, 2, 3, 4, 5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 7, 0, 1, 2, 3, 4, 5, 6, 7
    ]
  );
}

#[test]
fn composite_source_equal_service_and_linear_polls_with_idle_intermediates() {
  use core::cell::Cell;
  use std::rc::Rc;

  struct CountingIdleSource(Rc<Cell<usize>>);

  impl MarketSource for CountingIdleSource {
    type Checkpoint = u64;
    type Event = u8;
    type Filter = ();
    type Error = &'static str;

    fn set_filter(&mut self, (): ()) -> Result<(), Self::Error> {
      Ok(())
    }

    fn seek(&mut self, _: Option<&u64>) -> Result<(), Self::Error> {
      Ok(())
    }

    fn next_item(&mut self) -> NextItem<u64, u8, Self::Error> {
      self.0.set(self.0.get() + 1);
      Ok(None)
    }
  }

  let ts = Timestamp::UNIX_EPOCH;
  let make_ready = |id: u8, count: u64| {
    MockSource::new(
      (0..count).map(move |seq| Ok(SourceItem::Event(EventEnvelope::new(Some(ts), ts, seq, id)))),
    )
  };

  // Three-leaf composite with idle middle branch must serve A and C strictly 1:1.
  let idle_mid_polls = Rc::new(Cell::new(0usize));
  let mut trio = CompositeSource::new(make_ready(1, 4), CountingIdleSource(idle_mid_polls.clone()))
    .join(make_ready(3, 4));
  let mut trio_out = std::vec::Vec::new();
  while let Some(branch) = trio.next_item().unwrap() {
    let id = match branch {
      VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
      VenueBranch::Left(VenueBranch::Left(item)) => *item.into_event().unwrap().payload(),
      VenueBranch::Left(VenueBranch::Right(_)) => unreachable!("idle source emits no items"),
    };
    trio_out.push(id);
  }
  assert_eq!(trio_out, std::vec![1, 3, 1, 3, 1, 3, 1, 3]);
  // Four cycles plus one final all-idle sweep = 5 polls of the idle leaf.
  assert_eq!(idle_mid_polls.get(), 5);

  // Eight-leaf chained composite with 6 idle intermediate venues: 1:1 service and linear polls.
  let idle_polls = Rc::new(Cell::new(0usize));
  let mut chain = CompositeSource::new(make_ready(0, 4), CountingIdleSource(idle_polls.clone()))
    .join(CountingIdleSource(idle_polls.clone()))
    .join(CountingIdleSource(idle_polls.clone()))
    .join(CountingIdleSource(idle_polls.clone()))
    .join(CountingIdleSource(idle_polls.clone()))
    .join(CountingIdleSource(idle_polls.clone()))
    .join(make_ready(7, 4));

  let mut chain_out = std::vec::Vec::new();
  for _ in 0..8 {
    let branch = chain.next_item().unwrap().unwrap();
    let id = match branch {
      VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
      VenueBranch::Left(b) => match b {
        VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(
          VenueBranch::Left(VenueBranch::Left(item)),
        )))) => *item.into_event().unwrap().payload(),
        _ => unreachable!("idle intermediate sources emit no items"),
      },
    };
    chain_out.push(id);
  }
  assert_eq!(chain_out, std::vec![0, 7, 0, 7, 0, 7, 0, 7]);
  assert_eq!(idle_polls.get(), 4 * 6);
}

fn tagged_source(id: u8, count: u64) -> MockSource<u64, u8> {
  let ts = Timestamp::UNIX_EPOCH;
  MockSource::new(
    (0..count).map(move |seq| Ok(SourceItem::Event(EventEnvelope::new(Some(ts), ts, seq, id)))),
  )
}

#[test]
fn array_source_round_robin_tags_indices_and_skips_idle_slots() {
  let mut array = ArraySource::new([
    tagged_source(0, 2),
    tagged_source(1, 0),
    tagged_source(2, 3),
  ]);
  assert_eq!(array.len(), 3);
  assert!(!array.is_empty());

  let mut order = std::vec::Vec::new();
  while let Some(item) = array.next_item().unwrap() {
    let (index, item) = item.into_parts();
    assert_eq!(usize::from(*item.as_event().unwrap().payload()), index);
    order.push(index);
  }
  // Idle slot 1 is skipped; slots 0 and 2 alternate until slot 0 drains.
  assert_eq!(order, std::vec![0, 2, 0, 2, 2]);
  assert!(array.next_item().unwrap().is_none());
}

#[test]
fn array_source_tags_errors_and_controls_slots_by_index() {
  let failing = MockSource::<u64, u8>::new([Err("boom")]);
  let mut array = ArraySource::new([tagged_source(0, 0), failing]);

  let err = array.next_item().unwrap_err();
  assert_eq!(err.index(), 1);
  assert_eq!(*err.value(), "boom");

  assert_eq!(array.set_filter(1, "ETH-PERP"), Some(Ok(())));
  assert_eq!(array.get(1).unwrap().filter, Some("ETH-PERP"));
  assert_eq!(array.set_filter(2, "missing"), None);

  assert_eq!(array.seek(0, Some(&9u64)), Some(Ok(())));
  assert_eq!(array.get(0).unwrap().last_seek, Some(9u64));
  assert_eq!(array.seek(2, None), None);

  array.seek_all([Some(&3u64), None]).unwrap();
  assert_eq!(array.sources()[0].last_seek, Some(3u64));
  assert_eq!(array.sources()[1].last_seek, None);

  let [first, second] = array.into_inner();
  assert_eq!(first.last_seek, Some(3u64));
  assert_eq!(second.filter, Some("ETH-PERP"));
}

#[test]
fn zero_width_branches_never_receive_leaf_ranges() {
  let mut empty = ArraySource::<MockSource<u64, u8>, 0>::new([]);
  assert!(empty.is_empty());
  assert!(empty.next_item().unwrap().is_none());

  let mut empty_left = CompositeSource::new(
    ArraySource::<MockSource<u64, u8>, 0>::new([]),
    tagged_source(7, 2),
  );
  for _ in 0..2 {
    let item = empty_left.next_item().unwrap().unwrap();
    assert_eq!(
      *item.into_right().unwrap().into_event().unwrap().payload(),
      7
    );
  }
  assert!(empty_left.next_item().unwrap().is_none());

  let mut empty_right = CompositeSource::new(
    tagged_source(3, 1),
    ArraySource::<MockSource<u64, u8>, 0>::new([]),
  );
  let item = empty_right.next_item().unwrap().unwrap();
  assert_eq!(
    *item.into_left().unwrap().into_event().unwrap().payload(),
    3
  );
  assert!(empty_right.next_item().unwrap().is_none());

  let mut all_empty = CompositeSource::new(
    ArraySource::<MockSource<u64, u8>, 0>::new([]),
    ArraySource::<MockSource<u64, u8>, 0>::new([]),
  );
  assert!(all_empty.next_item().unwrap().is_none());
}

#[test]
fn array_source_slots_are_individual_leaves_inside_composite() {
  let mut tree = CompositeSource::new(
    ArraySource::new([tagged_source(0, 2), tagged_source(1, 2)]),
    tagged_source(2, 2),
  );

  let mut order = std::vec::Vec::new();
  while let Some(branch) = tree.next_item().unwrap() {
    let id = match branch {
      VenueBranch::Left(item) => {
        let (index, item) = item.into_parts();
        assert_eq!(usize::from(*item.as_event().unwrap().payload()), index);
        *item.as_event().unwrap().payload()
      }
      VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
    };
    order.push(id);
  }
  assert_eq!(order, std::vec![0, 1, 2, 0, 1, 2]);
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

  struct StrictAsyncSource<C, E> {
    pending_polls_per_item: usize,
    remaining_pending: usize,
    items: VecDeque<Result<SourceItem<C, E>, &'static str>>,
    eof_reached: bool,
    poll_count: usize,
    last_seek: Option<C>,
    fail_next_seek: bool,
  }

  impl<C, E> StrictAsyncSource<C, E> {
    fn new(
      pending_polls_per_item: usize,
      items: impl IntoIterator<Item = Result<SourceItem<C, E>, &'static str>>,
    ) -> Self {
      Self {
        pending_polls_per_item,
        remaining_pending: pending_polls_per_item,
        items: items.into_iter().collect(),
        eof_reached: false,
        poll_count: 0,
        last_seek: None,
        fail_next_seek: false,
      }
    }
  }

  impl<C: Checkpoint, E> AsyncMarketSource for StrictAsyncSource<C, E> {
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
      if self.fail_next_seek {
        self.fail_next_seek = false;
        return core::future::ready(Err("seek failed"));
      }
      self.last_seek = checkpoint.cloned();
      self.eof_reached = false;
      self.remaining_pending = self.pending_polls_per_item;
      core::future::ready(Ok(()))
    }

    fn poll_next_item(&mut self, cx: &mut Context<'_>) -> Poll<NextItem<C, E, Self::Error>> {
      assert!(!self.eof_reached, "StrictAsyncSource polled after EOF");
      self.poll_count += 1;
      if self.remaining_pending > 0 {
        self.remaining_pending -= 1;
        cx.waker().wake_by_ref();
        return Poll::Pending;
      }
      self.remaining_pending = self.pending_polls_per_item;
      match self.items.pop_front() {
        Some(Ok(item)) => Poll::Ready(Ok(Some(item))),
        Some(Err(err)) => Poll::Ready(Err(err)),
        None => {
          self.eof_reached = true;
          Poll::Ready(Ok(None))
        }
      }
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
  fn async_composite_preserves_pending_progress_without_starving_slow_branch() {
    let ts = Timestamp::UNIX_EPOCH;
    let slow_left = StrictAsyncSource::new(
      2,
      [Ok(SourceItem::Event(EventEnvelope::new(
        Some(ts),
        ts,
        10u64,
        "slow",
      )))],
    );
    let busy_right = StrictAsyncSource::new(
      0,
      [(0u32, "r0"), (1, "r1"), (2, "r2"), (3, "r3")]
        .into_iter()
        .map(|(cp, s)| Ok(SourceItem::Event(EventEnvelope::new(Some(ts), ts, cp, s)))),
    );

    let mut composite = CompositeSource::new(slow_left, busy_right);
    drive(composite.seek_both_async(Some(&1u64), Some(&2u32))).unwrap();
    assert_eq!(composite.left().last_seek, Some(1u64));
    assert_eq!(composite.right().last_seek, Some(2u32));

    // Poll 1: slow_left returns Pending (remaining 2 -> 1), busy_right resolves immediately.
    let mut cx = Context::from_waker(Waker::noop());
    let first = {
      let mut fut = pin!(composite.next_item_async());
      match fut.as_mut().poll(&mut cx) {
        Poll::Ready(res) => res.unwrap().unwrap(),
        Poll::Pending => panic!("busy_right should resolve on the first poll"),
      }
    };
    assert_eq!(
      *first.into_right().unwrap().into_event().unwrap().payload(),
      "r0"
    );

    // Poll 2: slow_left advances (remaining 1 -> 0), busy_right resolves "r1".
    let second = drive(composite.next_item_async()).unwrap().unwrap();
    assert_eq!(
      *second.into_right().unwrap().into_event().unwrap().payload(),
      "r1"
    );

    // Poll 3: slow_left retained its progress across sibling items and now resolves ahead of "r2".
    let third = drive(composite.next_item_async()).unwrap().unwrap();
    assert_eq!(
      *third.into_left().unwrap().into_event().unwrap().payload(),
      "slow"
    );

    // Remaining right items drain cleanly, and slow_left reaches EOF without being re-polled.
    let fourth = drive(composite.next_item_async()).unwrap().unwrap();
    assert_eq!(
      *fourth.into_right().unwrap().into_event().unwrap().payload(),
      "r2"
    );
    let fifth = drive(composite.next_item_async()).unwrap().unwrap();
    assert_eq!(
      *fifth.into_right().unwrap().into_event().unwrap().payload(),
      "r3"
    );

    // Drive slow_left to its terminal EOF (2 pending polls + 1 ready EOF), then right EOF.
    assert!(drive(composite.next_item_async()).unwrap().is_none());
    assert!(composite.is_left_eof());
    assert!(composite.is_right_eof());
    let left_polls = composite.left().poll_count;
    let right_polls = composite.right().poll_count;

    // Subsequent reads stay fused without touching either finished child.
    assert!(drive(composite.next_item_async()).unwrap().is_none());
    assert_eq!(composite.left().poll_count, left_polls);
    assert_eq!(composite.right().poll_count, right_polls);
  }

  #[test]
  fn async_composite_persists_eof_across_cancellation_and_seek() {
    let ts = Timestamp::UNIX_EPOCH;
    let empty_left = StrictAsyncSource::<u64, &'static str>::new(0, []);
    let delayed_right = StrictAsyncSource::new(
      1,
      [Ok(SourceItem::Event(EventEnvelope::new(
        Some(ts),
        ts,
        1u32,
        "r1",
      )))],
    );

    let mut composite = CompositeSource::new(empty_left, delayed_right);
    let mut cx = Context::from_waker(Waker::noop());

    // Poll once so left hits EOF while right is Pending, then cancel (drop) the outer future.
    {
      let mut fut = pin!(composite.next_item_async());
      assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Pending));
    }
    assert!(composite.is_left_eof());
    assert!(!composite.is_right_eof());
    assert_eq!(composite.left().poll_count, 1);

    // Next read must not re-poll empty_left (which would panic on re-poll after EOF).
    let item = drive(composite.next_item_async()).unwrap().unwrap();
    assert_eq!(
      *item.into_right().unwrap().into_event().unwrap().payload(),
      "r1"
    );
    assert_eq!(composite.left().poll_count, 1);

    assert!(drive(composite.next_item_async()).unwrap().is_none());
    assert!(composite.is_left_eof());
    assert!(composite.is_right_eof());
    assert_eq!(composite.left().poll_count, 1);

    // A failed seek keeps the left branch fused at EOF.
    composite.left_mut().fail_next_seek = true;
    assert_eq!(
      drive(composite.seek_left_async(Some(&9u64))),
      Err("seek failed")
    );
    assert!(composite.is_left_eof());
    assert!(drive(composite.next_item_async()).unwrap().is_none());
    assert_eq!(composite.left().poll_count, 1);

    // A successful seek clears left EOF and resumes polling only that branch.
    composite
      .left_mut()
      .items
      .push_back(Ok(SourceItem::Event(EventEnvelope::new(
        Some(ts),
        ts,
        9u64,
        "replayed",
      ))));
    drive(composite.seek_left_async(Some(&9u64))).unwrap();
    assert!(!composite.is_left_eof());
    assert!(composite.is_right_eof());

    let right_polls_before = composite.right().poll_count;
    let replayed = drive(composite.next_item_async()).unwrap().unwrap();
    assert_eq!(
      *replayed
        .into_left()
        .unwrap()
        .into_event()
        .unwrap()
        .payload(),
      "replayed"
    );
    assert_eq!(composite.right().poll_count, right_polls_before);

    assert!(drive(composite.next_item_async()).unwrap().is_none());
    assert!(composite.is_left_eof());
    assert!(composite.is_right_eof());
    assert_eq!(composite.right().poll_count, right_polls_before);

    // Explicit reset helpers clear EOF state when callers reposition children via `*_mut()`.
    composite.reset_left_eof();
    assert!(!composite.is_left_eof());
    assert!(composite.is_right_eof());
    composite.reset_right_eof();
    assert!(!composite.is_right_eof());
    composite.left_mut().eof_reached = false;
    composite.right_mut().eof_reached = false;
    assert!(drive(composite.next_item_async()).unwrap().is_none());
    assert!(composite.is_left_eof());
    assert!(composite.is_right_eof());
    composite.reset_eof();
    assert!(!composite.is_left_eof());
    assert!(!composite.is_right_eof());
  }

  #[test]
  fn async_composite_chained_joins_prevent_deep_branch_starvation() {
    let ts = Timestamp::UNIX_EPOCH;
    let slow_oldest = StrictAsyncSource::new(
      2,
      [Ok(SourceItem::Event(EventEnvelope::new(
        Some(ts),
        ts,
        0u64,
        0u8,
      )))],
    );
    let make_busy = |id: u8| {
      StrictAsyncSource::new(
        0,
        [0u64, 1, 2, 3]
          .into_iter()
          .map(move |seq| Ok(SourceItem::Event(EventEnvelope::new(Some(ts), ts, seq, id)))),
      )
    };

    let mut chain = CompositeSource::new(slow_oldest, make_busy(1))
      .join(make_busy(2))
      .join(make_busy(3))
      .join(make_busy(4))
      .join(make_busy(5))
      .join(make_busy(6))
      .join(make_busy(7));

    let mut seen_order = std::vec::Vec::new();
    while let Some(branch) = drive(chain.next_item_async()).unwrap() {
      let id = match branch {
        VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
        VenueBranch::Left(b) => match b {
          VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
          VenueBranch::Left(b) => match b {
            VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
            VenueBranch::Left(b) => match b {
              VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
              VenueBranch::Left(b) => match b {
                VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
                VenueBranch::Left(b) => match b {
                  VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
                  VenueBranch::Left(VenueBranch::Left(item)) => {
                    *item.into_event().unwrap().payload()
                  }
                  VenueBranch::Left(VenueBranch::Right(item)) => {
                    *item.into_event().unwrap().payload()
                  }
                },
              },
            },
          },
        },
      };
      seen_order.push(id);
    }

    // Oldest leaf (venue 0) needed 2 Pending polls and must still resolve within linear O(N) items.
    let oldest_pos = seen_order.iter().position(|&id| id == 0).unwrap();
    assert!(
      oldest_pos <= 16,
      "oldest branch resolved too late at index {oldest_pos}: {seen_order:?}"
    );
    assert_eq!(seen_order.len(), 1 + 7 * 4);
  }

  #[test]
  fn async_composite_nested_unilateral_seek_and_filter() {
    let ts = Timestamp::UNIX_EPOCH;
    let mut left_chained = CompositeSource::new(
      StrictAsyncSource::<u64, u8>::new(0, []),
      StrictAsyncSource::<u64, u8>::new(0, []),
    )
    .join(StrictAsyncSource::<u32, u8>::new(0, []));

    // Exhaust all branches so outer right_eof becomes true.
    assert!(drive(left_chained.next_item_async()).unwrap().is_none());
    assert!(left_chained.is_right_eof());

    // Unilateral right filter and seek work directly on the nested composite and clear right_eof.
    drive(left_chained.set_right_filter_async("SOL-PERP")).unwrap();
    left_chained
      .right_mut()
      .items
      .push_back(Ok(SourceItem::Event(EventEnvelope::new(
        Some(ts),
        ts,
        77u32,
        9u8,
      ))));
    drive(left_chained.seek_right_async(Some(&77u32))).unwrap();
    assert!(!left_chained.is_right_eof());
    assert_eq!(left_chained.right().last_seek, Some(77u32));

    let item = drive(left_chained.next_item_async()).unwrap().unwrap();
    assert_eq!(
      *item.into_right().unwrap().into_event().unwrap().payload(),
      9u8
    );

    let mut right_nested = CompositeSource::new(
      StrictAsyncSource::<u64, u8>::new(0, []),
      CompositeSource::new(
        StrictAsyncSource::<u32, u8>::new(0, []),
        StrictAsyncSource::<u16, u8>::new(0, []),
      ),
    );
    assert!(drive(right_nested.next_item_async()).unwrap().is_none());
    assert!(right_nested.is_left_eof());
    drive(right_nested.set_left_filter_async("BTC-PERP")).unwrap();
    drive(right_nested.seek_left_async(Some(&5u64))).unwrap();
    assert!(!right_nested.is_left_eof());
    assert_eq!(right_nested.left().last_seek, Some(5u64));
  }

  #[test]
  fn sync_seek_does_not_rearm_exhausted_async_cursor() {
    struct DualCursorSource {
      sync_seek: Option<u32>,
      async_eof: bool,
      async_polls: usize,
    }

    impl MarketSource for DualCursorSource {
      type Checkpoint = u32;
      type Event = u8;
      type Filter = ();
      type Error = &'static str;

      fn set_filter(&mut self, (): ()) -> Result<(), Self::Error> {
        Ok(())
      }

      fn seek(&mut self, checkpoint: Option<&u32>) -> Result<(), Self::Error> {
        self.sync_seek = checkpoint.copied();
        Ok(())
      }

      fn next_item(&mut self) -> NextItem<u32, u8, Self::Error> {
        Ok(None)
      }
    }

    impl AsyncMarketSource for DualCursorSource {
      type Checkpoint = u64;
      type Event = u8;
      type Filter = ();
      type Error = &'static str;

      fn set_filter(&mut self, (): ()) -> impl Future<Output = Result<(), Self::Error>> {
        core::future::ready(Ok(()))
      }

      fn seek(&mut self, _: Option<&u64>) -> impl Future<Output = Result<(), Self::Error>> {
        self.async_eof = false;
        core::future::ready(Ok(()))
      }

      fn poll_next_item(&mut self, _cx: &mut Context<'_>) -> Poll<NextItem<u64, u8, Self::Error>> {
        assert!(
          !self.async_eof,
          "exhausted async cursor must not be re-polled after sync seek"
        );
        self.async_polls += 1;
        self.async_eof = true;
        Poll::Ready(Ok(None))
      }
    }

    let left = DualCursorSource {
      sync_seek: None,
      async_eof: false,
      async_polls: 0,
    };
    let right = DualCursorSource {
      sync_seek: None,
      async_eof: false,
      async_polls: 0,
    };
    let mut composite = CompositeSource::new(left, right);

    assert!(drive(composite.next_item_async()).unwrap().is_none());
    assert!(composite.is_left_eof());
    assert!(composite.is_right_eof());
    assert_eq!(composite.left().async_polls, 1);
    assert_eq!(composite.right().async_polls, 1);

    // Synchronous seeks update only the MarketSource cursor and must preserve async EOF.
    composite.seek_left(Some(&10u32)).unwrap();
    composite.seek_right(Some(&20u32)).unwrap();
    composite.seek_both(Some(&11u32), Some(&21u32)).unwrap();
    assert_eq!(composite.left().sync_seek, Some(11u32));
    assert_eq!(composite.right().sync_seek, Some(21u32));
    assert!(composite.is_left_eof());
    assert!(composite.is_right_eof());

    assert!(drive(composite.next_item_async()).unwrap().is_none());
    assert_eq!(composite.left().async_polls, 1);
    assert_eq!(composite.right().async_polls, 1);
  }

  #[test]
  fn async_composite_equal_service_and_bounded_polls_with_pending_and_eof_intermediates() {
    use core::cell::Cell;
    use std::rc::Rc;

    struct TogglePendingAsync {
      polls: Rc<Cell<usize>>,
      finish: Rc<Cell<bool>>,
      eof_emitted: bool,
    }

    impl TogglePendingAsync {
      fn new(polls: Rc<Cell<usize>>, finish: Rc<Cell<bool>>) -> Self {
        Self {
          polls,
          finish,
          eof_emitted: false,
        }
      }
    }

    impl AsyncMarketSource for TogglePendingAsync {
      type Checkpoint = u64;
      type Event = u8;
      type Filter = ();
      type Error = &'static str;

      fn set_filter(&mut self, (): ()) -> impl Future<Output = Result<(), Self::Error>> {
        core::future::ready(Ok(()))
      }

      fn seek(&mut self, _: Option<&u64>) -> impl Future<Output = Result<(), Self::Error>> {
        self.eof_emitted = false;
        core::future::ready(Ok(()))
      }

      fn poll_next_item(&mut self, cx: &mut Context<'_>) -> Poll<NextItem<u64, u8, Self::Error>> {
        assert!(!self.eof_emitted, "polled intermediate branch after EOF");
        self.polls.set(self.polls.get() + 1);
        if self.finish.get() {
          self.eof_emitted = true;
          Poll::Ready(Ok(None))
        } else {
          cx.waker().wake_by_ref();
          Poll::Pending
        }
      }
    }

    let ts = Timestamp::UNIX_EPOCH;
    let make_ready = |id: u8, count: u64| {
      StrictAsyncSource::new(
        0,
        (0..count).map(move |seq| Ok(SourceItem::Event(EventEnvelope::new(Some(ts), ts, seq, id)))),
      )
    };

    // 1. Three-leaf composite with a pending middle branch that recovers once then hits EOF.
    let mid_pending = StrictAsyncSource::new(
      2,
      [Ok(SourceItem::Event(EventEnvelope::new(
        Some(ts),
        ts,
        0u64,
        2u8,
      )))],
    );
    let mut trio = CompositeSource::new(make_ready(1, 5), mid_pending).join(make_ready(3, 5));
    let mut trio_out = std::vec::Vec::new();
    while let Some(branch) = drive(trio.next_item_async()).unwrap() {
      let id = match branch {
        VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
        VenueBranch::Left(VenueBranch::Left(item)) => *item.into_event().unwrap().payload(),
        VenueBranch::Left(VenueBranch::Right(item)) => *item.into_event().unwrap().payload(),
      };
      trio_out.push(id);
    }
    assert_eq!(trio_out, std::vec![1, 3, 1, 3, 1, 2, 3, 1, 3, 1, 3]);
    assert!(trio.is_left_eof());
    assert!(trio.is_right_eof());

    // 2. Three-leaf composite with an immediately exhausted middle branch: 1:1 service and 1 poll.
    let mut trio_eof =
      CompositeSource::new(make_ready(1, 4), StrictAsyncSource::<u64, u8>::new(0, []))
        .join(make_ready(3, 4));
    let mut trio_eof_out = std::vec::Vec::new();
    while let Some(branch) = drive(trio_eof.next_item_async()).unwrap() {
      let id = match branch {
        VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
        VenueBranch::Left(VenueBranch::Left(item)) => *item.into_event().unwrap().payload(),
        VenueBranch::Left(VenueBranch::Right(_)) => unreachable!("empty branch emits no items"),
      };
      trio_eof_out.push(id);
    }
    assert_eq!(trio_eof_out, std::vec![1, 3, 1, 3, 1, 3, 1, 3]);
    assert_eq!(trio_eof.left().right().poll_count, 1);

    // 3. Sixteen-leaf chain: V0 ready, V1..V14 pending then EOF, V15 ready.
    let pending_polls = Rc::new(Cell::new(0usize));
    let finish_intermediates = Rc::new(Cell::new(false));
    let make_mid = || TogglePendingAsync::new(pending_polls.clone(), finish_intermediates.clone());

    let mut chain = CompositeSource::new(make_ready(0, 6), make_mid())
      .join(make_mid())
      .join(make_mid())
      .join(make_mid())
      .join(make_mid())
      .join(make_mid())
      .join(make_mid())
      .join(make_mid())
      .join(make_mid())
      .join(make_mid())
      .join(make_mid())
      .join(make_mid())
      .join(make_mid())
      .join(make_mid())
      .join(make_ready(15, 6));

    // Phase 1: 12 outputs while 14 intermediate branches are Pending.
    let mut phase1 = std::vec::Vec::new();
    for _ in 0..12 {
      let branch = drive(chain.next_item_async()).unwrap().unwrap();
      let id = match branch {
        VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
        VenueBranch::Left(b) => match b {
          VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(
            VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(
              VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(
                VenueBranch::Left(VenueBranch::Left(item)),
              )))),
            )))),
          )))) => *item.into_event().unwrap().payload(),
          _ => unreachable!("pending intermediate branches emit no items"),
        },
      };
      phase1.push(id);
    }
    assert_eq!(phase1, std::vec![0, 15, 0, 15, 0, 15, 0, 15, 0, 15, 0, 15]);
    // Exactly 1 poll per pending intermediate branch per 2-output cycle (6 * 14 = 84).
    assert_eq!(pending_polls.get(), 6 * 14);

    // Phase 2: exhaust all 14 intermediate branches and continue serving V0 and V15 1:1.
    finish_intermediates.set(true);
    for seq in 6..9 {
      chain
        .left_mut()
        .left_mut()
        .left_mut()
        .left_mut()
        .left_mut()
        .left_mut()
        .left_mut()
        .left_mut()
        .left_mut()
        .left_mut()
        .left_mut()
        .left_mut()
        .left_mut()
        .left_mut()
        .left_mut()
        .items
        .push_back(Ok(SourceItem::Event(EventEnvelope::new(
          Some(ts),
          ts,
          seq,
          0u8,
        ))));
      chain
        .right_mut()
        .items
        .push_back(Ok(SourceItem::Event(EventEnvelope::new(
          Some(ts),
          ts,
          seq,
          15u8,
        ))));
    }

    let mut phase2 = std::vec::Vec::new();
    while let Some(branch) = drive(chain.next_item_async()).unwrap() {
      let id = match branch {
        VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
        VenueBranch::Left(b) => match b {
          VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(
            VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(
              VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(VenueBranch::Left(
                VenueBranch::Left(VenueBranch::Left(item)),
              )))),
            )))),
          )))) => *item.into_event().unwrap().payload(),
          _ => unreachable!("exhausted intermediate branches emit no items"),
        },
      };
      phase2.push(id);
    }
    assert_eq!(phase2, std::vec![0, 15, 0, 15, 0, 15]);
    // Each intermediate branch was polled strictly once to observe EOF (+14), then never again.
    assert_eq!(pending_polls.get(), 6 * 14 + 14);
    assert!(chain.is_left_eof());
    assert!(chain.is_right_eof());
  }

  fn tagged_async(
    pending_polls_per_item: usize,
    id: u8,
    count: u64,
  ) -> StrictAsyncSource<u64, &'static str> {
    let ts = Timestamp::UNIX_EPOCH;
    let label: &'static str = match id {
      0 => "a0",
      1 => "a1",
      _ => "a2",
    };
    StrictAsyncSource::new(
      pending_polls_per_item,
      (0..count).map(move |seq| {
        Ok(SourceItem::Event(EventEnvelope::new(
          Some(ts),
          ts,
          seq,
          label,
        )))
      }),
    )
  }

  #[test]
  fn async_array_source_tracks_eof_per_slot_and_reactivates_on_seek() {
    let ts = Timestamp::UNIX_EPOCH;
    let mut array = ArraySource::new([
      tagged_async(0, 0, 2),
      tagged_async(1, 1, 1),
      tagged_async(0, 2, 0),
    ]);

    let mut order = std::vec::Vec::new();
    while let Some(item) = drive(array.next_item_async()).unwrap() {
      order.push(item.index());
    }
    // Slot 1 needs one pending poll per item, so slot 0 is served again while it waits.
    assert_eq!(order, std::vec![0, 0, 1]);
    assert!(array.is_all_eof());
    assert_eq!(array.is_eof(0), Some(true));
    assert_eq!(array.is_eof(1), Some(true));
    assert_eq!(array.is_eof(2), Some(true));
    assert_eq!(array.is_eof(3), None);

    // Finished slots are never polled again (StrictAsyncSource panics on re-poll after EOF).
    let polls: std::vec::Vec<usize> = array.sources().iter().map(|s| s.poll_count).collect();
    assert!(drive(array.next_item_async()).unwrap().is_none());
    let polls_after: std::vec::Vec<usize> = array.sources().iter().map(|s| s.poll_count).collect();
    assert_eq!(polls, polls_after);

    // A failed seek keeps the slot at EOF; an out-of-range seek reports `None`.
    array.get_mut(0).unwrap().fail_next_seek = true;
    assert_eq!(drive(array.seek_async(0, None)), Some(Err("seek failed")));
    assert_eq!(array.is_eof(0), Some(true));
    assert_eq!(drive(array.seek_async(9, None)), None);

    // A successful seek reactivates only that slot.
    array
      .get_mut(1)
      .unwrap()
      .items
      .push_back(Ok(SourceItem::Event(EventEnvelope::new(
        Some(ts),
        ts,
        5u64,
        "replayed",
      ))));
    assert_eq!(drive(array.seek_async(1, Some(&5u64))), Some(Ok(())));
    assert_eq!(array.is_eof(1), Some(false));
    assert!(!array.is_all_eof());
    assert_eq!(array.get(1).unwrap().last_seek, Some(5u64));
    let replayed = drive(array.next_item_async()).unwrap().unwrap();
    assert_eq!(replayed.index(), 1);
    assert_eq!(
      *replayed.into_value().into_event().unwrap().payload(),
      "replayed"
    );
    assert!(drive(array.next_item_async()).unwrap().is_none());
    assert!(array.is_all_eof());

    // Explicit resets clear only the array's EOF flags; repositioning the venues themselves is the
    // caller's job, which `seek_all_async` does for every slot.
    assert!(!array.reset_eof(7));
    assert!(array.reset_eof(2));
    assert_eq!(array.is_eof(2), Some(false));
    array.reset_all_eof();
    assert!(!array.is_all_eof());
    for slot in 0..3 {
      assert_eq!(array.is_eof(slot), Some(false));
    }
    drive(array.seek_all_async([Some(&1u64), Some(&2u64), None])).unwrap();
    assert!(!array.is_all_eof());
    assert_eq!(array.get(0).unwrap().last_seek, Some(1u64));
    assert_eq!(array.get(2).unwrap().last_seek, None);
    assert!(drive(array.next_item_async()).unwrap().is_none());
    assert!(array.is_all_eof());
  }

  #[test]
  fn async_zero_width_branches_are_exhausted_without_polling() {
    let mut empty = ArraySource::<StrictAsyncSource<u64, &'static str>, 0>::new([]);
    assert!(empty.is_all_eof());
    assert!(drive(empty.next_item_async()).unwrap().is_none());

    let mut tree = CompositeSource::new(
      ArraySource::<StrictAsyncSource<u64, &'static str>, 0>::new([]),
      tagged_async(1, 0, 2),
    );
    for _ in 0..2 {
      let item = drive(tree.next_item_async()).unwrap().unwrap();
      assert_eq!(
        *item.into_right().unwrap().into_event().unwrap().payload(),
        "a0"
      );
    }
    assert!(drive(tree.next_item_async()).unwrap().is_none());
    assert!(tree.is_right_eof());

    let mut all_empty = CompositeSource::new(
      ArraySource::<StrictAsyncSource<u64, &'static str>, 0>::new([]),
      ArraySource::<StrictAsyncSource<u64, &'static str>, 0>::new([]),
    );
    assert!(drive(all_empty.next_item_async()).unwrap().is_none());
  }

  #[test]
  fn async_array_source_slots_share_composite_round_robin() {
    let mut tree = CompositeSource::new(
      ArraySource::new([tagged_async(0, 0, 2), tagged_async(0, 1, 2)]),
      tagged_async(0, 2, 2),
    );

    let mut order = std::vec::Vec::new();
    while let Some(branch) = drive(tree.next_item_async()).unwrap() {
      let label = match branch {
        VenueBranch::Left(item) => *item.into_value().into_event().unwrap().payload(),
        VenueBranch::Right(item) => *item.into_event().unwrap().payload(),
      };
      order.push(label);
    }
    assert_eq!(order, std::vec!["a0", "a1", "a2", "a0", "a1", "a2"]);
    assert!(tree.is_left_eof());
    assert!(tree.is_right_eof());
    assert!(tree.left().is_all_eof());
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
