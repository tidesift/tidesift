//! Market source contracts, continuity events, and zero-overhead multi-venue composition.
//!
//! Single-venue sources implement [`MarketSource`] (synchronous, zero-allocation) and optionally
//! `AsyncMarketSource` (behind the `async` feature, using native RPITIT `core::future::Future`
//! with zero `BoxFuture` or runtime dependencies). Multi-venue streams compose via the flat
//! homogeneous [`ArraySource`] and the heterogeneous binary [`CompositeSource`] (built as balanced
//! trees with [`composite_source!`](crate::composite_source)). Both preserve each venue's
//! independent [`Checkpoint`] and [`ContinuityEvent`] without fabricating any global cross-venue
//! sequence number.

use core::fmt;

use crate::time::{EventEnvelope, Timestamp};

/// A monotonically comparable position marker within a single market source stream.
///
/// Checkpoints define a total order within their own venue or replay stream. Multi-venue
/// composition via [`CompositeSource`] keeps each venue's checkpoint strictly independent rather
/// than fabricating a fake global order across venues.
pub trait Checkpoint: Clone + Ord {}

macro_rules! impl_primitive_checkpoint {
  ($($ty:ty),* $(,)?) => {
    $(impl Checkpoint for $ty {})*
  };
}

impl_primitive_checkpoint!(
  u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize, Timestamp
);

impl<A: Checkpoint, B: Checkpoint> Checkpoint for (A, B) {}
impl<A: Checkpoint, B: Checkpoint, C: Checkpoint> Checkpoint for (A, B, C) {}

/// Categorizes why a market data stream experienced a discontinuity gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GapReason {
  /// Sequence numbers jumped, indicating missed messages or frames.
  SequenceGap,
  /// The upstream transport disconnected and reconnected.
  Reconnect,
  /// A local ring or channel overflowed and dropped frames.
  BufferOverflow,
  /// The upstream venue explicitly signaled a data gap.
  UpstreamSignal,
  /// The cause of the gap was not classified.
  Unknown,
}

impl GapReason {
  /// Returns the canonical snake-case string representation of this gap reason.
  #[inline]
  pub const fn as_str(&self) -> &'static str {
    match self {
      Self::SequenceGap => "sequence_gap",
      Self::Reconnect => "reconnect",
      Self::BufferOverflow => "buffer_overflow",
      Self::UpstreamSignal => "upstream_signal",
      Self::Unknown => "unknown",
    }
  }
}

impl fmt::Display for GapReason {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.as_str())
  }
}

/// Structured metadata describing a detected discontinuity gap in a market data stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GapInfo {
  reason: GapReason,
  from_timestamp: Option<Timestamp>,
  to_timestamp: Option<Timestamp>,
  missed_count: Option<u64>,
}

impl GapInfo {
  /// Creates a gap descriptor with the given [`GapReason`] and no bounds set yet.
  #[inline]
  pub const fn new(reason: GapReason) -> Self {
    Self {
      reason,
      from_timestamp: None,
      to_timestamp: None,
      missed_count: None,
    }
  }

  /// Records the last known timestamp before the gap began.
  #[must_use]
  #[inline]
  pub const fn with_from_timestamp(mut self, from_timestamp: Timestamp) -> Self {
    self.from_timestamp = Some(from_timestamp);
    self
  }

  /// Records the first known timestamp after the gap ended.
  #[must_use]
  #[inline]
  pub const fn with_to_timestamp(mut self, to_timestamp: Timestamp) -> Self {
    self.to_timestamp = Some(to_timestamp);
    self
  }

  /// Records the number of missed messages or sequence steps, if known.
  #[must_use]
  #[inline]
  pub const fn with_missed_count(mut self, missed_count: u64) -> Self {
    self.missed_count = Some(missed_count);
    self
  }

  /// Returns why the gap occurred.
  #[inline]
  pub const fn reason(&self) -> GapReason {
    self.reason
  }

  /// Returns the timestamp immediately preceding the gap, if known.
  #[inline]
  pub const fn from_timestamp(&self) -> Option<Timestamp> {
    self.from_timestamp
  }

  /// Returns the timestamp immediately following the gap, if known.
  #[inline]
  pub const fn to_timestamp(&self) -> Option<Timestamp> {
    self.to_timestamp
  }

  /// Returns the estimated or exact number of missed messages, if known.
  #[inline]
  pub const fn missed_count(&self) -> Option<u64> {
    self.missed_count
  }
}

/// Stream continuity notification emitted by a market source alongside normal events.
///
/// Covers venue session epoch resets, reconnect or sequence gaps, full L2 snapshot resyncs, and
/// on-chain DEX reorganizations requiring rollback to an earlier checkpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContinuityEvent<C> {
  /// The venue reset its session epoch; prior sequence numbers are no longer comparable.
  EpochReset,
  /// One or more events may have been lost between checkpoints.
  Gap(GapInfo),
  /// Downstream state should resynchronize from a fresh full snapshot.
  SnapshotResync,
  /// Previously emitted state after the enclosed checkpoint was invalidated.
  Rollback(C),
}

impl<C> ContinuityEvent<C> {
  /// Returns `true` if this event is [`Self::EpochReset`].
  #[inline]
  pub const fn is_epoch_reset(&self) -> bool {
    matches!(self, Self::EpochReset)
  }

  /// Returns `true` if this event is [`Self::Gap`].
  #[inline]
  pub const fn is_gap(&self) -> bool {
    matches!(self, Self::Gap(_))
  }

  /// Returns `true` if this event is [`Self::SnapshotResync`].
  #[inline]
  pub const fn is_snapshot_resync(&self) -> bool {
    matches!(self, Self::SnapshotResync)
  }

  /// Returns `true` if this event is [`Self::Rollback`].
  #[inline]
  pub const fn is_rollback(&self) -> bool {
    matches!(self, Self::Rollback(_))
  }

  /// Returns the [`GapInfo`] payload when this event is [`Self::Gap`].
  #[inline]
  pub const fn as_gap(&self) -> Option<&GapInfo> {
    match self {
      Self::Gap(info) => Some(info),
      _ => None,
    }
  }

  /// Returns a reference to the rollback checkpoint when this event is [`Self::Rollback`].
  #[inline]
  pub const fn as_rollback(&self) -> Option<&C> {
    match self {
      Self::Rollback(checkpoint) => Some(checkpoint),
      _ => None,
    }
  }

  /// Consumes the event and returns the rollback checkpoint if this is [`Self::Rollback`].
  #[inline]
  pub fn into_rollback(self) -> Option<C> {
    match self {
      Self::Rollback(checkpoint) => Some(checkpoint),
      _ => None,
    }
  }

  /// Transforms the checkpoint inside [`Self::Rollback`], leaving other variants unchanged.
  #[inline]
  pub fn map_checkpoint<C2>(self, f: impl FnOnce(C) -> C2) -> ContinuityEvent<C2> {
    match self {
      Self::EpochReset => ContinuityEvent::EpochReset,
      Self::Gap(info) => ContinuityEvent::Gap(info),
      Self::SnapshotResync => ContinuityEvent::SnapshotResync,
      Self::Rollback(checkpoint) => ContinuityEvent::Rollback(f(checkpoint)),
    }
  }
}

/// An item produced by a single-venue [`MarketSource`] (or `AsyncMarketSource`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceItem<C, E> {
  /// A market event carrying its dual timestamps and checkpoint.
  Event(EventEnvelope<C, E>),
  /// A stream continuity notification.
  Continuity(ContinuityEvent<C>),
}

impl<C, E> SourceItem<C, E> {
  /// Returns `true` if this item is [`Self::Event`].
  #[inline]
  pub const fn is_event(&self) -> bool {
    matches!(self, Self::Event(_))
  }

  /// Returns `true` if this item is [`Self::Continuity`].
  #[inline]
  pub const fn is_continuity(&self) -> bool {
    matches!(self, Self::Continuity(_))
  }

  /// Borrows the inner [`EventEnvelope`] if this item is [`Self::Event`].
  #[inline]
  pub const fn as_event(&self) -> Option<&EventEnvelope<C, E>> {
    match self {
      Self::Event(envelope) => Some(envelope),
      Self::Continuity(_) => None,
    }
  }

  /// Borrows the inner [`ContinuityEvent`] if this item is [`Self::Continuity`].
  #[inline]
  pub const fn as_continuity(&self) -> Option<&ContinuityEvent<C>> {
    match self {
      Self::Continuity(event) => Some(event),
      Self::Event(_) => None,
    }
  }

  /// Consumes the item and returns the inner [`EventEnvelope`] if this is [`Self::Event`].
  #[inline]
  pub fn into_event(self) -> Option<EventEnvelope<C, E>> {
    match self {
      Self::Event(envelope) => Some(envelope),
      Self::Continuity(_) => None,
    }
  }

  /// Consumes the item and returns the inner [`ContinuityEvent`] if this is [`Self::Continuity`].
  #[inline]
  pub fn into_continuity(self) -> Option<ContinuityEvent<C>> {
    match self {
      Self::Continuity(event) => Some(event),
      Self::Event(_) => None,
    }
  }

  /// Transforms the payload inside [`Self::Event`], leaving continuity notifications unchanged.
  #[inline]
  pub fn map_event<U>(self, f: impl FnOnce(E) -> U) -> SourceItem<C, U> {
    match self {
      Self::Event(envelope) => SourceItem::Event(envelope.map_payload(f)),
      Self::Continuity(event) => SourceItem::Continuity(event),
    }
  }

  /// Transforms the checkpoint inside both events and rollback continuity notifications.
  #[inline]
  pub fn map_checkpoint<C2>(self, f: impl FnOnce(C) -> C2) -> SourceItem<C2, E> {
    match self {
      Self::Event(envelope) => SourceItem::Event(envelope.map_checkpoint(f)),
      Self::Continuity(event) => SourceItem::Continuity(event.map_checkpoint(f)),
    }
  }
}

/// Identifies which branch of a [`CompositeSource`] produced an item or error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VenueBranch<L, R> {
  /// Value emitted by the left source branch.
  Left(L),
  /// Value emitted by the right source branch.
  Right(R),
}

impl<L, R> VenueBranch<L, R> {
  /// Returns `true` if this value came from the left branch.
  #[inline]
  pub const fn is_left(&self) -> bool {
    matches!(self, Self::Left(_))
  }

  /// Returns `true` if this value came from the right branch.
  #[inline]
  pub const fn is_right(&self) -> bool {
    matches!(self, Self::Right(_))
  }

  /// Borrows the left value if this is [`Self::Left`].
  #[inline]
  pub const fn as_left(&self) -> Option<&L> {
    match self {
      Self::Left(left) => Some(left),
      Self::Right(_) => None,
    }
  }

  /// Borrows the right value if this is [`Self::Right`].
  #[inline]
  pub const fn as_right(&self) -> Option<&R> {
    match self {
      Self::Right(right) => Some(right),
      Self::Left(_) => None,
    }
  }

  /// Consumes the branch and returns the left value if this is [`Self::Left`].
  #[inline]
  pub fn into_left(self) -> Option<L> {
    match self {
      Self::Left(left) => Some(left),
      Self::Right(_) => None,
    }
  }

  /// Consumes the branch and returns the right value if this is [`Self::Right`].
  #[inline]
  pub fn into_right(self) -> Option<R> {
    match self {
      Self::Right(right) => Some(right),
      Self::Left(_) => None,
    }
  }

  /// Transforms the left value if present.
  #[inline]
  pub fn map_left<L2>(self, f: impl FnOnce(L) -> L2) -> VenueBranch<L2, R> {
    match self {
      Self::Left(left) => VenueBranch::Left(f(left)),
      Self::Right(right) => VenueBranch::Right(right),
    }
  }

  /// Transforms the right value if present.
  #[inline]
  pub fn map_right<R2>(self, f: impl FnOnce(R) -> R2) -> VenueBranch<L, R2> {
    match self {
      Self::Left(left) => VenueBranch::Left(left),
      Self::Right(right) => VenueBranch::Right(f(right)),
    }
  }
}

/// A value tagged with the slot index of the [`ArraySource`] venue that produced it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Indexed<T> {
  index: usize,
  value: T,
}

impl<T> Indexed<T> {
  /// Tags `value` with the slot `index` that produced it.
  #[inline]
  pub const fn new(index: usize, value: T) -> Self {
    Self { index, value }
  }

  /// Returns the slot index of the venue that produced this value.
  #[inline]
  pub const fn index(&self) -> usize {
    self.index
  }

  /// Borrows the tagged value.
  #[inline]
  pub const fn value(&self) -> &T {
    &self.value
  }

  /// Consumes the tag and returns the value.
  #[inline]
  pub fn into_value(self) -> T {
    self.value
  }

  /// Consumes the tag and returns `(index, value)`.
  #[inline]
  pub fn into_parts(self) -> (usize, T) {
    (self.index, self.value)
  }

  /// Transforms the value while keeping its slot index.
  #[inline]
  pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Indexed<U> {
    Indexed {
      index: self.index,
      value: f(self.value),
    }
  }
}

/// Result returned by [`MarketSource::next_item`] (and `AsyncMarketSource::next_item`).
pub type NextItem<C, E, Err> = Result<Option<SourceItem<C, E>>, Err>;

/// Synchronous, zero-allocation single-venue market data source contract.
///
/// Covers both live market feeds and historical archive replay sources (such as Parquet replay).
pub trait MarketSource {
  /// Venue-local monotonic checkpoint type.
  type Checkpoint: Checkpoint;
  /// Domain event payload emitted by this source.
  type Event;
  /// Subscription or replay filter pushdown descriptor.
  type Filter;
  /// Source transport, decode, or replay error type.
  type Error;

  /// Configures the active subscription or replay filter on this source.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if the source rejects or cannot apply the filter.
  fn set_filter(&mut self, filter: Self::Filter) -> Result<(), Self::Error>;

  /// Positions the source to resume after `checkpoint`, or from its initial position when `None`.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if seeking fails or the checkpoint is out of range.
  fn seek(&mut self, checkpoint: Option<&Self::Checkpoint>) -> Result<(), Self::Error>;

  /// Polls the next event or continuity signal from this source.
  ///
  /// Returns `Ok(None)` when the stream has ended or no item is immediately available.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if reading or decoding the next item fails.
  fn next_item(&mut self) -> NextItem<Self::Checkpoint, Self::Event, Self::Error>;
}

/// Asynchronous single-venue market data source contract using native RPITIT futures.
///
/// Requires no runtime dependency (`tokio` or `async-std`) and allocates no `BoxFuture`.
#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
pub trait AsyncMarketSource {
  /// Venue-local monotonic checkpoint type.
  type Checkpoint: Checkpoint;
  /// Domain event payload emitted by this source.
  type Event;
  /// Subscription or replay filter pushdown descriptor.
  type Filter;
  /// Source transport, decode, or replay error type.
  type Error;

  /// Asynchronously configures the active subscription or replay filter on this source.
  fn set_filter(
    &mut self,
    filter: Self::Filter,
  ) -> impl core::future::Future<Output = Result<(), Self::Error>>;

  /// Asynchronously positions the source to resume after `checkpoint`, or from its initial
  /// position when `None`.
  fn seek(
    &mut self,
    checkpoint: Option<&Self::Checkpoint>,
  ) -> impl core::future::Future<Output = Result<(), Self::Error>>;

  /// Polls for the next event or continuity signal, retaining any in-progress async state inside
  /// `self` across `Poll::Pending` returns.
  ///
  /// Returns `Poll::Ready(Ok(None))` when the stream has permanently ended (EOF). Callers (such
  /// as [`CompositeSource`]) must not poll a source again after observing `Ok(None)` unless it
  /// has been successfully repositioned (for example via [`Self::seek`]) or explicitly
  /// reactivated.
  fn poll_next_item(
    &mut self,
    cx: &mut core::task::Context<'_>,
  ) -> core::task::Poll<NextItem<Self::Checkpoint, Self::Event, Self::Error>>;

  /// Asynchronously awaits the next event or continuity signal from this source using native
  /// RPITIT `impl Future` over [`Self::poll_next_item`] with zero heap allocation.
  ///
  /// Implementors should normally retain this default implementation so direct `next_item` calls
  /// and [`CompositeSource`] polling observe identical behavior.
  #[inline]
  fn next_item(
    &mut self,
  ) -> impl core::future::Future<Output = NextItem<Self::Checkpoint, Self::Event, Self::Error>> {
    core::future::poll_fn(|cx| self.poll_next_item(cx))
  }
}

/// Crate-private plumbing that seals the polling traits and carries leaf-range scheduling state.
///
/// The items are `pub` so they may appear in the sealed traits' signatures, but the module is
/// private, so downstream crates can neither implement the traits nor construct a `LeafRange` to
/// drive leaf-range polling themselves.
mod sealed {
  /// Half-open leaf index range `start..end` within one source subtree.
  pub struct LeafRange {
    pub(crate) start: usize,
    pub(crate) end: usize,
  }

  impl LeafRange {
    #[inline]
    pub(crate) const fn new(start: usize, end: usize) -> Self {
      Self { start, end }
    }
  }

  /// Item or error produced by the leaf at `index` within the polled subtree.
  pub struct LeafHit<T, E> {
    pub(crate) index: usize,
    pub(crate) result: Result<T, E>,
  }

  /// Outcome of an asynchronous leaf-range poll.
  #[cfg(feature = "async")]
  pub type AsyncLeafPoll<T, E> = core::task::Poll<Option<LeafHit<T, E>>>;

  /// Restricts `SourcePoll` to every `MarketSource` and this crate's combinators.
  pub trait Sealed {}

  /// Restricts `AsyncSourcePoll` to every `AsyncMarketSource` and this crate's combinators.
  #[cfg(feature = "async")]
  pub trait AsyncSealed {}
}

/// Sums two subtree leaf counts, failing constant evaluation if the total overflows `usize`.
const fn checked_leaf_sum(left: usize, right: usize) -> usize {
  match left.checked_add(right) {
    Some(total) => total,
    None => panic!("composite source leaf count overflows usize"),
  }
}

/// Returns the round-robin cursor that follows leaf `index` in a tree of `total` leaves.
#[inline]
const fn next_cursor(index: usize, total: usize) -> usize {
  let next = index.saturating_add(1);
  if next < total { next } else { 0 }
}

/// Synchronous polling interface unifying single-venue [`MarketSource`]s, flat [`ArraySource`]
/// groups, and nested [`CompositeSource`] trees.
///
/// This trait is sealed. It is implemented for every [`MarketSource`] and for this crate's
/// combinators only, which keeps every tree's leaf count exact; implement [`MarketSource`] to make
/// a type usable here.
pub trait SourcePoll: sealed::Sealed {
  /// Number of single-venue leaf sources represented by this source or tree.
  #[doc(hidden)]
  const LEAF_COUNT: usize = 1;

  /// Output item yielded by this source or composite tree.
  type Item;
  /// Error yielded by this source or composite tree.
  type Error;

  /// Polls the next item without fabricating cross-venue ordering.
  ///
  /// # Errors
  ///
  /// Returns [`Self::Error`] if the underlying source encounters an error.
  fn poll_next_item(&mut self) -> Result<Option<Self::Item>, Self::Error>;

  /// Polls the leaves in `range`, in order and without wrapping, stopping at the first leaf that
  /// yields an item or error and reporting that leaf's index within this subtree.
  #[doc(hidden)]
  #[inline]
  fn poll_leaf_range(
    &mut self,
    range: sealed::LeafRange,
  ) -> Option<sealed::LeafHit<Self::Item, Self::Error>> {
    if range.start != 0 || range.end == 0 {
      return None;
    }
    match self.poll_next_item() {
      Ok(Some(item)) => Some(sealed::LeafHit {
        index: 0,
        result: Ok(item),
      }),
      Err(err) => Some(sealed::LeafHit {
        index: 0,
        result: Err(err),
      }),
      Ok(None) => None,
    }
  }
}

impl<S: MarketSource> sealed::Sealed for S {}

impl<S: MarketSource> SourcePoll for S {
  type Item = SourceItem<S::Checkpoint, S::Event>;
  type Error = S::Error;

  #[inline]
  fn poll_next_item(&mut self) -> Result<Option<Self::Item>, Self::Error> {
    self.next_item()
  }
}

/// Asynchronous polling interface unifying single-venue [`AsyncMarketSource`]s, flat
/// [`ArraySource`] groups, and nested [`CompositeSource`] trees.
///
/// This trait is sealed. It is implemented for every [`AsyncMarketSource`] and for this crate's
/// combinators only, which keeps every tree's leaf count exact; implement [`AsyncMarketSource`] to
/// make a type usable here.
#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
pub trait AsyncSourcePoll: sealed::AsyncSealed {
  /// Number of single-venue leaf sources represented by this source or tree.
  #[doc(hidden)]
  const LEAF_COUNT: usize = 1;

  /// Output item yielded by this source or composite tree.
  type Item;
  /// Error yielded by this source or composite tree.
  type Error;

  /// Polls for the next item without fabricating cross-venue ordering, preserving pending read
  /// progress inside `self`.
  ///
  /// Returns `Poll::Ready(Ok(None))` upon terminal EOF. Callers must not poll again after
  /// terminal EOF unless the source is successfully repositioned or reactivated.
  fn poll_next_item_async(
    &mut self,
    cx: &mut core::task::Context<'_>,
  ) -> core::task::Poll<Result<Option<Self::Item>, Self::Error>>;

  /// Polls the leaves in `range`, in order and without wrapping.
  ///
  /// Returns `Poll::Ready(Some(hit))` for the first leaf that yields an item or error,
  /// `Poll::Pending` if no leaf in `range` was ready and at least one returned `Poll::Pending`, or
  /// `Poll::Ready(None)` if every leaf in `range` is at terminal EOF.
  #[doc(hidden)]
  #[inline]
  fn poll_leaf_range_async(
    &mut self,
    range: sealed::LeafRange,
    cx: &mut core::task::Context<'_>,
  ) -> sealed::AsyncLeafPoll<Self::Item, Self::Error> {
    use core::task::Poll;

    if range.start != 0 || range.end == 0 {
      return Poll::Ready(None);
    }
    match self.poll_next_item_async(cx) {
      Poll::Ready(Ok(Some(item))) => Poll::Ready(Some(sealed::LeafHit {
        index: 0,
        result: Ok(item),
      })),
      Poll::Ready(Err(err)) => Poll::Ready(Some(sealed::LeafHit {
        index: 0,
        result: Err(err),
      })),
      Poll::Ready(Ok(None)) => Poll::Ready(None),
      Poll::Pending => Poll::Pending,
    }
  }

  /// Returns `true` once every leaf of this subtree has reported terminal EOF.
  #[doc(hidden)]
  #[inline]
  fn is_exhausted(&self) -> bool {
    false
  }
}

#[cfg(feature = "async")]
impl<S: AsyncMarketSource> sealed::AsyncSealed for S {}

#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
impl<S: AsyncMarketSource> AsyncSourcePoll for S {
  type Item = SourceItem<S::Checkpoint, S::Event>;
  type Error = S::Error;

  #[inline]
  fn poll_next_item_async(
    &mut self,
    cx: &mut core::task::Context<'_>,
  ) -> core::task::Poll<Result<Option<Self::Item>, Self::Error>> {
    self.poll_next_item(cx)
  }
}

/// Item type yielded by a synchronous [`CompositeSource`].
pub type CompositeItem<L, R> = VenueBranch<<L as SourcePoll>::Item, <R as SourcePoll>::Item>;

/// Error type yielded by a synchronous [`CompositeSource`].
pub type CompositeError<L, R> = VenueBranch<<L as SourcePoll>::Error, <R as SourcePoll>::Error>;

/// Item type yielded by an asynchronous [`CompositeSource`].
#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
pub type AsyncCompositeItem<L, R> =
  VenueBranch<<L as AsyncSourcePoll>::Item, <R as AsyncSourcePoll>::Item>;

/// Error type yielded by an asynchronous [`CompositeSource`].
#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
pub type AsyncCompositeError<L, R> =
  VenueBranch<<L as AsyncSourcePoll>::Error, <R as AsyncSourcePoll>::Error>;

/// Zero-overhead generic combinator composing two venue sources (or subtrees) while preserving
/// each venue's independent [`Checkpoint`] and [`ContinuityEvent`].
///
/// Every leaf venue in a `CompositeSource` tree has a fixed index in left-to-right order. Polling
/// starts at the leaf after the one that last produced an item or error and sweeps the tree once,
/// so continuously ready venues are served strictly in turn, and a call that finds no ready venue
/// polls each live venue at most once. A zero-width branch (such as `ArraySource<S, 0>`) is
/// skipped. Leaf counts that would overflow `usize` are rejected during constant evaluation.
///
/// Producing one item visits the composite nodes on the path to the supplying leaf, so the cost
/// per item grows with tree depth. Build trees with [`composite_source!`](crate::composite_source)
/// for `O(log N)` depth, or group homogeneous venues in an [`ArraySource`].
///
/// Synchronous and asynchronous polling keep independent cursors. Async terminal EOF is recorded
/// per branch and cleared only by a successful async seek or an explicit reset.
#[derive(Debug, Clone)]
pub struct CompositeSource<L, R> {
  left: L,
  right: R,
  cursor: usize,
  #[cfg(feature = "async")]
  async_cursor: usize,
  #[cfg(feature = "async")]
  left_eof: bool,
  #[cfg(feature = "async")]
  right_eof: bool,
}

impl<L, R> CompositeSource<L, R> {
  /// Combines two sources into a fair round-robin composite source.
  #[inline]
  pub const fn new(left: L, right: R) -> Self {
    Self {
      left,
      right,
      cursor: 0,
      #[cfg(feature = "async")]
      async_cursor: 0,
      #[cfg(feature = "async")]
      left_eof: false,
      #[cfg(feature = "async")]
      right_eof: false,
    }
  }

  /// Appends an additional source branch, producing a nested composite tree with zero allocation.
  ///
  /// Each call adds one level of depth: chaining `join` over `N` venues yields depth `N - 1`, so
  /// every item costs `O(N)` composite visits. Prefer
  /// [`composite_source!`](crate::composite_source) or [`ArraySource`] for more than a few venues.
  #[must_use]
  #[inline]
  pub const fn join<N>(self, next: N) -> CompositeSource<Self, N> {
    CompositeSource::new(self, next)
  }

  /// Borrows the left source branch.
  #[inline]
  pub const fn left(&self) -> &L {
    &self.left
  }

  /// Borrows the right source branch.
  #[inline]
  pub const fn right(&self) -> &R {
    &self.right
  }

  /// Mutably borrows the left source branch.
  ///
  /// In async mode, if the caller repositions a finished child directly through this accessor,
  /// call `reset_left_eof` so the composite resumes polling that branch.
  #[inline]
  pub const fn left_mut(&mut self) -> &mut L {
    &mut self.left
  }

  /// Mutably borrows the right source branch.
  ///
  /// In async mode, if the caller repositions a finished child directly through this accessor,
  /// call `reset_right_eof` so the composite resumes polling that branch.
  #[inline]
  pub const fn right_mut(&mut self) -> &mut R {
    &mut self.right
  }

  /// Returns `true` if the left branch has reported terminal async EOF and has not been
  /// repositioned or reactivated.
  #[cfg(feature = "async")]
  #[cfg_attr(docsrs, doc(cfg(feature = "async")))]
  #[inline]
  pub const fn is_left_eof(&self) -> bool {
    self.left_eof
  }

  /// Returns `true` if the right branch has reported terminal async EOF and has not been
  /// repositioned or reactivated.
  #[cfg(feature = "async")]
  #[cfg_attr(docsrs, doc(cfg(feature = "async")))]
  #[inline]
  pub const fn is_right_eof(&self) -> bool {
    self.right_eof
  }

  /// Reactivates async polling for the left branch after it previously reported terminal EOF.
  #[cfg(feature = "async")]
  #[cfg_attr(docsrs, doc(cfg(feature = "async")))]
  #[inline]
  pub fn reset_left_eof(&mut self) {
    self.left_eof = false;
  }

  /// Reactivates async polling for the right branch after it previously reported terminal EOF.
  #[cfg(feature = "async")]
  #[cfg_attr(docsrs, doc(cfg(feature = "async")))]
  #[inline]
  pub fn reset_right_eof(&mut self) {
    self.right_eof = false;
  }

  /// Reactivates async polling for both branches after terminal EOF.
  #[cfg(feature = "async")]
  #[cfg_attr(docsrs, doc(cfg(feature = "async")))]
  #[inline]
  pub fn reset_eof(&mut self) {
    self.left_eof = false;
    self.right_eof = false;
  }

  /// Consumes the composite source and returns `(left, right)`.
  #[inline]
  pub fn into_parts(self) -> (L, R) {
    (self.left, self.right)
  }
}

impl<L, R> sealed::Sealed for CompositeSource<L, R> {}

impl<L: SourcePoll, R: SourcePoll> SourcePoll for CompositeSource<L, R> {
  const LEAF_COUNT: usize = checked_leaf_sum(L::LEAF_COUNT, R::LEAF_COUNT);

  type Item = VenueBranch<L::Item, R::Item>;
  type Error = VenueBranch<L::Error, R::Error>;

  fn poll_leaf_range(
    &mut self,
    range: sealed::LeafRange,
  ) -> Option<sealed::LeafHit<Self::Item, Self::Error>> {
    let left_width = L::LEAF_COUNT;
    let start = range.start;
    let end = range.end.min(Self::LEAF_COUNT);
    if start >= end {
      return None;
    }

    if start < left_width {
      let left_range = sealed::LeafRange::new(start, end.min(left_width));
      if let Some(hit) = self.left.poll_leaf_range(left_range) {
        return Some(sealed::LeafHit {
          index: hit.index,
          result: hit.result.map(VenueBranch::Left).map_err(VenueBranch::Left),
        });
      }
    }

    if end > left_width {
      let right_range = sealed::LeafRange::new(start.saturating_sub(left_width), end - left_width);
      if let Some(hit) = self.right.poll_leaf_range(right_range) {
        return Some(sealed::LeafHit {
          index: left_width + hit.index,
          result: hit
            .result
            .map(VenueBranch::Right)
            .map_err(VenueBranch::Right),
        });
      }
    }

    None
  }

  fn poll_next_item(&mut self) -> Result<Option<Self::Item>, Self::Error> {
    let total = Self::LEAF_COUNT;
    let start = if self.cursor < total { self.cursor } else { 0 };

    for range in [
      sealed::LeafRange::new(start, total),
      sealed::LeafRange::new(0, start),
    ] {
      if let Some(hit) = self.poll_leaf_range(range) {
        self.cursor = next_cursor(hit.index, total);
        return hit.result.map(Some);
      }
    }

    Ok(None)
  }
}

impl<L: SourcePoll, R: SourcePoll> CompositeSource<L, R> {
  /// Polls the next tagged item from either branch using leaf-indexed round-robin priority.
  ///
  /// # Errors
  ///
  /// Returns [`VenueBranch::Left`] or [`VenueBranch::Right`] wrapping the failing branch's error.
  #[inline]
  pub fn next_item(&mut self) -> Result<Option<CompositeItem<L, R>>, CompositeError<L, R>> {
    <Self as SourcePoll>::poll_next_item(self)
  }
}

impl<L: MarketSource, R> CompositeSource<L, R> {
  /// Configures the filter on the left venue source independently.
  ///
  /// # Errors
  ///
  /// Returns `L::Error` if configuring the left source fails.
  #[inline]
  pub fn set_left_filter(&mut self, filter: L::Filter) -> Result<(), L::Error> {
    self.left.set_filter(filter)
  }

  /// Seeks the left synchronous [`MarketSource`] to its own independent checkpoint.
  ///
  /// Because synchronous and asynchronous cursors may be independent, this method does not alter
  /// async EOF state; use `seek_left_async` or `reset_left_eof` when repositioning an async
  /// cursor.
  ///
  /// # Errors
  ///
  /// Returns `L::Error` if seeking the left source fails.
  #[inline]
  pub fn seek_left(&mut self, checkpoint: Option<&L::Checkpoint>) -> Result<(), L::Error> {
    self.left.seek(checkpoint)
  }
}

impl<L, R: MarketSource> CompositeSource<L, R> {
  /// Configures the filter on the right venue source independently.
  ///
  /// # Errors
  ///
  /// Returns `R::Error` if configuring the right source fails.
  #[inline]
  pub fn set_right_filter(&mut self, filter: R::Filter) -> Result<(), R::Error> {
    self.right.set_filter(filter)
  }

  /// Seeks the right synchronous [`MarketSource`] to its own independent checkpoint.
  ///
  /// Because synchronous and asynchronous cursors may be independent, this method does not alter
  /// async EOF state; use `seek_right_async` or `reset_right_eof` when repositioning an async
  /// cursor.
  ///
  /// # Errors
  ///
  /// Returns `R::Error` if seeking the right source fails.
  #[inline]
  pub fn seek_right(&mut self, checkpoint: Option<&R::Checkpoint>) -> Result<(), R::Error> {
    self.right.seek(checkpoint)
  }
}

impl<L: MarketSource, R: MarketSource> CompositeSource<L, R> {
  /// Seeks both synchronous [`MarketSource`] branches using their independent checkpoints.
  ///
  /// Seeks `left` first and then `right`. If `right` fails after `left` succeeded, `left` retains
  /// its updated position because venue streams are independent. This method does not alter async
  /// EOF state.
  ///
  /// # Errors
  ///
  /// Returns [`VenueBranch::Left`] or [`VenueBranch::Right`] wrapping the failing venue's error.
  #[inline]
  pub fn seek_both(
    &mut self,
    left: Option<&L::Checkpoint>,
    right: Option<&R::Checkpoint>,
  ) -> Result<(), VenueBranch<L::Error, R::Error>> {
    self.left.seek(left).map_err(VenueBranch::Left)?;
    self.right.seek(right).map_err(VenueBranch::Right)?;
    Ok(())
  }
}

#[cfg(feature = "async")]
impl<L, R> sealed::AsyncSealed for CompositeSource<L, R> {}

#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
impl<L: AsyncSourcePoll, R: AsyncSourcePoll> AsyncSourcePoll for CompositeSource<L, R> {
  const LEAF_COUNT: usize = checked_leaf_sum(L::LEAF_COUNT, R::LEAF_COUNT);

  type Item = VenueBranch<L::Item, R::Item>;
  type Error = VenueBranch<L::Error, R::Error>;

  #[inline]
  fn is_exhausted(&self) -> bool {
    (self.left_eof || L::LEAF_COUNT == 0) && (self.right_eof || R::LEAF_COUNT == 0)
  }

  fn poll_leaf_range_async(
    &mut self,
    range: sealed::LeafRange,
    cx: &mut core::task::Context<'_>,
  ) -> sealed::AsyncLeafPoll<Self::Item, Self::Error> {
    use core::task::Poll;

    let left_width = L::LEAF_COUNT;
    let right_width = R::LEAF_COUNT;
    let start = range.start;
    let end = range.end.min(Self::LEAF_COUNT);
    if start >= end {
      return Poll::Ready(None);
    }

    let mut pending = false;

    if start < left_width && !self.left_eof {
      let left_end = end.min(left_width);
      let covers_left = start == 0 && left_end == left_width;
      match self
        .left
        .poll_leaf_range_async(sealed::LeafRange::new(start, left_end), cx)
      {
        Poll::Ready(Some(hit)) => {
          return Poll::Ready(Some(sealed::LeafHit {
            index: hit.index,
            result: hit.result.map(VenueBranch::Left).map_err(VenueBranch::Left),
          }));
        }
        Poll::Ready(None) => {
          if covers_left || self.left.is_exhausted() {
            self.left_eof = true;
          }
        }
        Poll::Pending => pending = true,
      }
    }

    if end > left_width && !self.right_eof {
      let right_start = start.saturating_sub(left_width);
      let right_end = end - left_width;
      let covers_right = right_start == 0 && right_end == right_width;
      match self
        .right
        .poll_leaf_range_async(sealed::LeafRange::new(right_start, right_end), cx)
      {
        Poll::Ready(Some(hit)) => {
          return Poll::Ready(Some(sealed::LeafHit {
            index: left_width + hit.index,
            result: hit
              .result
              .map(VenueBranch::Right)
              .map_err(VenueBranch::Right),
          }));
        }
        Poll::Ready(None) => {
          if covers_right || self.right.is_exhausted() {
            self.right_eof = true;
          }
        }
        Poll::Pending => pending = true,
      }
    }

    if pending {
      Poll::Pending
    } else {
      Poll::Ready(None)
    }
  }

  fn poll_next_item_async(
    &mut self,
    cx: &mut core::task::Context<'_>,
  ) -> core::task::Poll<Result<Option<Self::Item>, Self::Error>> {
    use core::task::Poll;

    if self.is_exhausted() {
      return Poll::Ready(Ok(None));
    }

    let total = Self::LEAF_COUNT;
    let start = if self.async_cursor < total {
      self.async_cursor
    } else {
      0
    };

    let mut pending = false;
    for range in [
      sealed::LeafRange::new(start, total),
      sealed::LeafRange::new(0, start),
    ] {
      match self.poll_leaf_range_async(range, cx) {
        Poll::Ready(Some(hit)) => {
          self.async_cursor = next_cursor(hit.index, total);
          return Poll::Ready(hit.result.map(Some));
        }
        Poll::Ready(None) => {}
        Poll::Pending => pending = true,
      }
    }

    if pending {
      Poll::Pending
    } else {
      // Both sweeps together cover every leaf, and none is ready or pending.
      self.left_eof = true;
      self.right_eof = true;
      Poll::Ready(Ok(None))
    }
  }
}

#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
impl<L: AsyncSourcePoll, R: AsyncSourcePoll> CompositeSource<L, R> {
  /// Asynchronously awaits the next tagged item from either branch using leaf-indexed round-robin
  /// priority, preserving pending child state across sibling items and persisting terminal EOF
  /// per branch until repositioned or explicitly reactivated.
  #[inline]
  pub fn next_item_async(
    &mut self,
  ) -> impl core::future::Future<
    Output = Result<Option<AsyncCompositeItem<L, R>>, AsyncCompositeError<L, R>>,
  > {
    core::future::poll_fn(|cx| <Self as AsyncSourcePoll>::poll_next_item_async(self, cx))
  }
}

#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
impl<L: AsyncMarketSource, R> CompositeSource<L, R> {
  /// Asynchronously configures the filter on the left venue source independently.
  ///
  /// # Errors
  ///
  /// Returns `L::Error` if configuring the left source fails.
  #[inline]
  pub async fn set_left_filter_async(&mut self, filter: L::Filter) -> Result<(), L::Error> {
    self.left.set_filter(filter).await
  }

  /// Asynchronously seeks the left venue source to its own independent checkpoint, clearing any
  /// recorded left async EOF only if repositioning succeeds.
  ///
  /// # Errors
  ///
  /// Returns `L::Error` if seeking the left source fails.
  #[inline]
  pub async fn seek_left_async(
    &mut self,
    checkpoint: Option<&L::Checkpoint>,
  ) -> Result<(), L::Error> {
    self.left.seek(checkpoint).await?;
    self.left_eof = false;
    Ok(())
  }
}

#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
impl<L, R: AsyncMarketSource> CompositeSource<L, R> {
  /// Asynchronously configures the filter on the right venue source independently.
  ///
  /// # Errors
  ///
  /// Returns `R::Error` if configuring the right source fails.
  #[inline]
  pub async fn set_right_filter_async(&mut self, filter: R::Filter) -> Result<(), R::Error> {
    self.right.set_filter(filter).await
  }

  /// Asynchronously seeks the right venue source to its own independent checkpoint, clearing any
  /// recorded right async EOF only if repositioning succeeds.
  ///
  /// # Errors
  ///
  /// Returns `R::Error` if seeking the right source fails.
  #[inline]
  pub async fn seek_right_async(
    &mut self,
    checkpoint: Option<&R::Checkpoint>,
  ) -> Result<(), R::Error> {
    self.right.seek(checkpoint).await?;
    self.right_eof = false;
    Ok(())
  }
}

#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
impl<L: AsyncMarketSource, R: AsyncMarketSource> CompositeSource<L, R> {
  /// Asynchronously seeks both venue sources using their independent checkpoints, clearing each
  /// branch's async EOF state upon successful repositioning.
  ///
  /// Seeks `left` first and then `right`. If `right` fails after `left` succeeded, `left` retains
  /// its updated position and reactivated state because venue streams are independent.
  ///
  /// # Errors
  ///
  /// Returns [`VenueBranch::Left`] or [`VenueBranch::Right`] wrapping the failing venue's error.
  #[inline]
  pub async fn seek_both_async(
    &mut self,
    left: Option<&L::Checkpoint>,
    right: Option<&R::Checkpoint>,
  ) -> Result<(), VenueBranch<L::Error, R::Error>> {
    self.left.seek(left).await.map_err(VenueBranch::Left)?;
    self.left_eof = false;
    self.right.seek(right).await.map_err(VenueBranch::Right)?;
    self.right_eof = false;
    Ok(())
  }
}

/// Item type yielded by a synchronous [`ArraySource`] over venues of type `S`.
pub type ArrayItem<S> =
  Indexed<SourceItem<<S as MarketSource>::Checkpoint, <S as MarketSource>::Event>>;

/// Error type yielded by a synchronous [`ArraySource`] over venues of type `S`.
pub type ArrayError<S> = Indexed<<S as MarketSource>::Error>;

/// Item type yielded by an asynchronous [`ArraySource`] over venues of type `S`.
#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
pub type AsyncArrayItem<S> =
  Indexed<SourceItem<<S as AsyncMarketSource>::Checkpoint, <S as AsyncMarketSource>::Event>>;

/// Error type yielded by an asynchronous [`ArraySource`] over venues of type `S`.
#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
pub type AsyncArrayError<S> = Indexed<<S as AsyncMarketSource>::Error>;

/// Flat, zero-allocation round-robin group of `N` homogeneous venue sources stored in `[S; N]`.
///
/// Every item or error is tagged with the [`Indexed::index`] of the slot that produced it, and each
/// slot keeps its own independent [`Checkpoint`] and [`ContinuityEvent`] stream. Polling starts at
/// the slot after the one that last produced an item or error, so continuously ready slots are
/// served strictly in turn and a ready item costs a single slot poll. A call that finds no ready
/// slot polls each live slot at most once. `ArraySource<S, 0>` is valid: it never yields an item
/// and is at terminal EOF from the start.
///
/// `S` may implement [`MarketSource`], `AsyncMarketSource`, or both. Synchronous and asynchronous
/// polling keep independent cursors. Async terminal EOF is recorded per slot and cleared only by
/// a successful `seek_async` or `seek_all_async`, or by an explicit `reset_eof` or
/// `reset_all_eof`.
///
/// An `ArraySource` can also be a branch of a [`CompositeSource`], where its slots take part in the
/// tree-wide round-robin as individual leaves.
#[derive(Debug, Clone)]
pub struct ArraySource<S, const N: usize> {
  sources: [S; N],
  cursor: usize,
  #[cfg(feature = "async")]
  async_cursor: usize,
  #[cfg(feature = "async")]
  eof: [bool; N],
  #[cfg(feature = "async")]
  live: usize,
}

impl<S, const N: usize> ArraySource<S, N> {
  /// Groups `N` venue sources into a fair round-robin array source.
  #[inline]
  pub const fn new(sources: [S; N]) -> Self {
    Self {
      sources,
      cursor: 0,
      #[cfg(feature = "async")]
      async_cursor: 0,
      #[cfg(feature = "async")]
      eof: [false; N],
      #[cfg(feature = "async")]
      live: N,
    }
  }

  /// Returns the number of venue slots, `N`.
  #[inline]
  pub const fn len(&self) -> usize {
    N
  }

  /// Returns `true` if this array has no venue slots.
  #[inline]
  pub const fn is_empty(&self) -> bool {
    N == 0
  }

  /// Borrows the venue source in slot `index`, or returns `None` if `index >= N`.
  #[inline]
  pub fn get(&self, index: usize) -> Option<&S> {
    self.sources.get(index)
  }

  /// Mutably borrows the venue source in slot `index`, or returns `None` if `index >= N`.
  ///
  /// In async mode, if the caller repositions a finished venue directly through this accessor,
  /// call `reset_eof` so the array resumes polling that slot.
  #[inline]
  pub fn get_mut(&mut self, index: usize) -> Option<&mut S> {
    self.sources.get_mut(index)
  }

  /// Borrows all venue sources in slot order.
  #[inline]
  pub const fn sources(&self) -> &[S; N] {
    &self.sources
  }

  /// Consumes the array source and returns its venue sources in slot order.
  #[inline]
  pub fn into_inner(self) -> [S; N] {
    self.sources
  }

  /// Returns whether slot `index` has reported terminal async EOF, or `None` if `index >= N`.
  #[cfg(feature = "async")]
  #[cfg_attr(docsrs, doc(cfg(feature = "async")))]
  #[inline]
  pub fn is_eof(&self, index: usize) -> Option<bool> {
    self.eof.get(index).copied()
  }

  /// Returns `true` once every slot has reported terminal async EOF.
  #[cfg(feature = "async")]
  #[cfg_attr(docsrs, doc(cfg(feature = "async")))]
  #[inline]
  pub const fn is_all_eof(&self) -> bool {
    self.live == 0
  }

  /// Reactivates async polling for slot `index` after it reported terminal EOF.
  ///
  /// Returns `false` if `index >= N`.
  #[cfg(feature = "async")]
  #[cfg_attr(docsrs, doc(cfg(feature = "async")))]
  #[inline]
  pub fn reset_eof(&mut self, index: usize) -> bool {
    match self.eof.get_mut(index) {
      Some(done) => {
        if *done {
          *done = false;
          self.live += 1;
        }
        true
      }
      None => false,
    }
  }

  /// Reactivates async polling for every slot.
  #[cfg(feature = "async")]
  #[cfg_attr(docsrs, doc(cfg(feature = "async")))]
  #[inline]
  pub fn reset_all_eof(&mut self) {
    self.eof = [false; N];
    self.live = N;
  }
}

impl<S: MarketSource, const N: usize> ArraySource<S, N> {
  /// Polls the next slot-tagged item using round-robin priority across slots.
  ///
  /// # Errors
  ///
  /// Returns the failing slot's error tagged with that slot's index.
  #[inline]
  pub fn next_item(&mut self) -> Result<Option<ArrayItem<S>>, ArrayError<S>> {
    <Self as SourcePoll>::poll_next_item(self)
  }

  /// Configures the filter on the venue in slot `index`.
  ///
  /// Returns `None` if `index >= N`, otherwise the venue's own result.
  #[inline]
  pub fn set_filter(&mut self, index: usize, filter: S::Filter) -> Option<Result<(), S::Error>> {
    self
      .sources
      .get_mut(index)
      .map(|source| source.set_filter(filter))
  }

  /// Seeks the venue in slot `index` to its own independent checkpoint.
  ///
  /// Returns `None` if `index >= N`, otherwise the venue's own result. This method does not alter
  /// async EOF state.
  #[inline]
  pub fn seek(
    &mut self,
    index: usize,
    checkpoint: Option<&S::Checkpoint>,
  ) -> Option<Result<(), S::Error>> {
    self
      .sources
      .get_mut(index)
      .map(|source| source.seek(checkpoint))
  }

  /// Seeks every venue to its own checkpoint, in slot order.
  ///
  /// Slots seeked before a failing slot keep their new positions. This method does not alter
  /// async EOF state.
  ///
  /// # Errors
  ///
  /// Returns the first failing slot's error tagged with that slot's index.
  pub fn seek_all(
    &mut self,
    checkpoints: [Option<&S::Checkpoint>; N],
  ) -> Result<(), ArrayError<S>> {
    for (index, (source, checkpoint)) in self.sources.iter_mut().zip(checkpoints).enumerate() {
      source
        .seek(checkpoint)
        .map_err(|err| Indexed::new(index, err))?;
    }
    Ok(())
  }
}

impl<S, const N: usize> sealed::Sealed for ArraySource<S, N> {}

impl<S: MarketSource, const N: usize> SourcePoll for ArraySource<S, N> {
  const LEAF_COUNT: usize = N;

  type Item = ArrayItem<S>;
  type Error = ArrayError<S>;

  fn poll_leaf_range(
    &mut self,
    range: sealed::LeafRange,
  ) -> Option<sealed::LeafHit<Self::Item, Self::Error>> {
    let start = range.start;
    let slots = self.sources.get_mut(start..range.end.min(N))?;
    for (offset, source) in slots.iter_mut().enumerate() {
      let index = start + offset;
      match MarketSource::next_item(source) {
        Ok(Some(item)) => {
          return Some(sealed::LeafHit {
            index,
            result: Ok(Indexed::new(index, item)),
          });
        }
        Err(err) => {
          return Some(sealed::LeafHit {
            index,
            result: Err(Indexed::new(index, err)),
          });
        }
        Ok(None) => {}
      }
    }
    None
  }

  fn poll_next_item(&mut self) -> Result<Option<Self::Item>, Self::Error> {
    let start = if self.cursor < N { self.cursor } else { 0 };

    for range in [
      sealed::LeafRange::new(start, N),
      sealed::LeafRange::new(0, start),
    ] {
      if let Some(hit) = self.poll_leaf_range(range) {
        self.cursor = next_cursor(hit.index, N);
        return hit.result.map(Some);
      }
    }

    Ok(None)
  }
}

#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
impl<S: AsyncMarketSource, const N: usize> ArraySource<S, N> {
  /// Asynchronously awaits the next slot-tagged item using round-robin priority across slots,
  /// preserving pending slot state across items and skipping slots at terminal EOF.
  #[inline]
  pub fn next_item_async(
    &mut self,
  ) -> impl core::future::Future<Output = Result<Option<AsyncArrayItem<S>>, AsyncArrayError<S>>> {
    core::future::poll_fn(|cx| <Self as AsyncSourcePoll>::poll_next_item_async(self, cx))
  }

  /// Asynchronously configures the filter on the venue in slot `index`.
  ///
  /// Returns `None` if `index >= N`, otherwise the venue's own result.
  #[inline]
  pub async fn set_filter_async(
    &mut self,
    index: usize,
    filter: S::Filter,
  ) -> Option<Result<(), S::Error>> {
    Some(self.sources.get_mut(index)?.set_filter(filter).await)
  }

  /// Asynchronously seeks the venue in slot `index` to its own independent checkpoint, clearing
  /// that slot's async EOF only if repositioning succeeds.
  ///
  /// Returns `None` if `index >= N`, otherwise the venue's own result.
  #[inline]
  pub async fn seek_async(
    &mut self,
    index: usize,
    checkpoint: Option<&S::Checkpoint>,
  ) -> Option<Result<(), S::Error>> {
    let result = self.sources.get_mut(index)?.seek(checkpoint).await;
    if result.is_ok() {
      self.reset_eof(index);
    }
    Some(result)
  }

  /// Asynchronously seeks every venue to its own checkpoint, in slot order, clearing each slot's
  /// async EOF once its own seek succeeds.
  ///
  /// Slots seeked before a failing slot keep their new positions and reactivated state.
  ///
  /// # Errors
  ///
  /// Returns the first failing slot's error tagged with that slot's index.
  pub async fn seek_all_async(
    &mut self,
    checkpoints: [Option<&S::Checkpoint>; N],
  ) -> Result<(), AsyncArrayError<S>> {
    for (index, ((source, done), checkpoint)) in self
      .sources
      .iter_mut()
      .zip(self.eof.iter_mut())
      .zip(checkpoints)
      .enumerate()
    {
      source
        .seek(checkpoint)
        .await
        .map_err(|err| Indexed::new(index, err))?;
      if *done {
        *done = false;
        self.live += 1;
      }
    }
    Ok(())
  }
}

#[cfg(feature = "async")]
impl<S, const N: usize> sealed::AsyncSealed for ArraySource<S, N> {}

#[cfg(feature = "async")]
#[cfg_attr(docsrs, doc(cfg(feature = "async")))]
impl<S: AsyncMarketSource, const N: usize> AsyncSourcePoll for ArraySource<S, N> {
  const LEAF_COUNT: usize = N;

  type Item = AsyncArrayItem<S>;
  type Error = AsyncArrayError<S>;

  #[inline]
  fn is_exhausted(&self) -> bool {
    self.live == 0
  }

  fn poll_leaf_range_async(
    &mut self,
    range: sealed::LeafRange,
    cx: &mut core::task::Context<'_>,
  ) -> sealed::AsyncLeafPoll<Self::Item, Self::Error> {
    use core::task::Poll;

    let start = range.start;
    let end = range.end.min(N);
    let (Some(slots), Some(flags)) = (
      self.sources.get_mut(start..end),
      self.eof.get_mut(start..end),
    ) else {
      return Poll::Ready(None);
    };

    let mut pending = false;
    for (offset, (source, done)) in slots.iter_mut().zip(flags.iter_mut()).enumerate() {
      if *done {
        continue;
      }
      let index = start + offset;
      match AsyncMarketSource::poll_next_item(source, cx) {
        Poll::Ready(Ok(Some(item))) => {
          return Poll::Ready(Some(sealed::LeafHit {
            index,
            result: Ok(Indexed::new(index, item)),
          }));
        }
        Poll::Ready(Err(err)) => {
          return Poll::Ready(Some(sealed::LeafHit {
            index,
            result: Err(Indexed::new(index, err)),
          }));
        }
        Poll::Ready(Ok(None)) => {
          *done = true;
          self.live = self.live.saturating_sub(1);
        }
        Poll::Pending => pending = true,
      }
    }

    if pending {
      Poll::Pending
    } else {
      Poll::Ready(None)
    }
  }

  fn poll_next_item_async(
    &mut self,
    cx: &mut core::task::Context<'_>,
  ) -> core::task::Poll<Result<Option<Self::Item>, Self::Error>> {
    use core::task::Poll;

    if self.live == 0 {
      return Poll::Ready(Ok(None));
    }

    let start = if self.async_cursor < N {
      self.async_cursor
    } else {
      0
    };

    let mut pending = false;
    for range in [
      sealed::LeafRange::new(start, N),
      sealed::LeafRange::new(0, start),
    ] {
      match self.poll_leaf_range_async(range, cx) {
        Poll::Ready(Some(hit)) => {
          self.async_cursor = next_cursor(hit.index, N);
          return Poll::Ready(hit.result.map(Some));
        }
        Poll::Ready(None) => {}
        Poll::Pending => pending = true,
      }
    }

    if pending {
      Poll::Pending
    } else {
      Poll::Ready(Ok(None))
    }
  }
}

/// Builds a balanced [`CompositeSource`] tree from one or more venue sources or subtrees.
///
/// Adjacent arguments are paired level by level, so `N` arguments produce a tree of depth
/// `ceil(log2(N))` rather than the depth `N - 1` of a [`CompositeSource::join`] chain. Arguments
/// keep their order as leaf order, and a single argument expands to itself. The expansion only
/// calls `CompositeSource::new`, so it allocates nothing and is usable in `const` contexts.
///
/// Expansion depth grows linearly with the argument count, so very large venue sets may reach the
/// compiler's macro recursion limit; group homogeneous venues in an [`ArraySource`] instead.
#[macro_export]
macro_rules! composite_source {
  ($single:expr $(,)?) => {
    $single
  };
  ($($source:expr),+ $(,)?) => {
    $crate::__composite_source_pairs!([] $($source),+)
  };
}

/// Pairs adjacent arguments into `CompositeSource` nodes for one level of `composite_source!`.
#[doc(hidden)]
#[macro_export]
macro_rules! __composite_source_pairs {
  ([$($paired:expr),*] $left:expr, $right:expr, $($rest:expr),+) => {
    $crate::__composite_source_pairs!(
      [$($paired,)* $crate::CompositeSource::new($left, $right)] $($rest),+
    )
  };
  ([$($paired:expr),*] $left:expr, $right:expr) => {
    $crate::composite_source!($($paired,)* $crate::CompositeSource::new($left, $right))
  };
  ([$($paired:expr),*] $last:expr) => {
    $crate::composite_source!($($paired,)* $last)
  };
}

#[cfg(feature = "serde")]
mod serde_impls {
  use core::{fmt, marker::PhantomData};

  use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, EnumAccess, IgnoredAny, MapAccess, SeqAccess, VariantAccess, Visitor},
    ser::SerializeStruct,
  };

  use super::{ContinuityEvent, EventEnvelope, GapInfo, GapReason, SourceItem, VenueBranch};
  use crate::time::Timestamp;

  const GAP_REASON_VARIANTS: &[&str] = &[
    "sequence_gap",
    "reconnect",
    "buffer_overflow",
    "upstream_signal",
    "unknown",
  ];

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl Serialize for GapReason {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      serializer.serialize_str(self.as_str())
    }
  }

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl<'de> Deserialize<'de> for GapReason {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      struct ReasonVisitor;

      impl Visitor<'_> for ReasonVisitor {
        type Value = GapReason;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
          formatter.write_str("a gap reason string")
        }

        fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
          match value {
            "sequence_gap" => Ok(GapReason::SequenceGap),
            "reconnect" => Ok(GapReason::Reconnect),
            "buffer_overflow" => Ok(GapReason::BufferOverflow),
            "upstream_signal" => Ok(GapReason::UpstreamSignal),
            "unknown" => Ok(GapReason::Unknown),
            other => Err(E::unknown_variant(other, GAP_REASON_VARIANTS)),
          }
        }
      }

      deserializer.deserialize_str(ReasonVisitor)
    }
  }

  const GAP_INFO_FIELDS: &[&str] = &["reason", "from_timestamp", "to_timestamp", "missed_count"];

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl Serialize for GapInfo {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      let mut state = serializer.serialize_struct("GapInfo", GAP_INFO_FIELDS.len())?;
      state.serialize_field("reason", &self.reason)?;
      state.serialize_field("from_timestamp", &self.from_timestamp)?;
      state.serialize_field("to_timestamp", &self.to_timestamp)?;
      state.serialize_field("missed_count", &self.missed_count)?;
      state.end()
    }
  }

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl<'de> Deserialize<'de> for GapInfo {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      enum Field {
        Reason,
        FromTimestamp,
        ToTimestamp,
        MissedCount,
        Ignore,
      }

      impl<'de> Deserialize<'de> for Field {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
          struct FieldVisitor;

          impl Visitor<'_> for FieldVisitor {
            type Value = Field;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
              formatter
                .write_str("one of `reason`, `from_timestamp`, `to_timestamp`, or `missed_count`")
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
              match value {
                0 => Ok(Field::Reason),
                1 => Ok(Field::FromTimestamp),
                2 => Ok(Field::ToTimestamp),
                3 => Ok(Field::MissedCount),
                _ => Ok(Field::Ignore),
              }
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
              match value {
                "reason" => Ok(Field::Reason),
                "from_timestamp" => Ok(Field::FromTimestamp),
                "to_timestamp" => Ok(Field::ToTimestamp),
                "missed_count" => Ok(Field::MissedCount),
                _ => Ok(Field::Ignore),
              }
            }

            fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
              match value {
                b"reason" => Ok(Field::Reason),
                b"from_timestamp" => Ok(Field::FromTimestamp),
                b"to_timestamp" => Ok(Field::ToTimestamp),
                b"missed_count" => Ok(Field::MissedCount),
                _ => Ok(Field::Ignore),
              }
            }
          }

          deserializer.deserialize_identifier(FieldVisitor)
        }
      }

      struct GapInfoVisitor;

      impl<'de> Visitor<'de> for GapInfoVisitor {
        type Value = GapInfo;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
          formatter.write_str("struct GapInfo")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
          let reason = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(0, &self))?;
          let from_timestamp = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(1, &self))?;
          let to_timestamp = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(2, &self))?;
          let missed_count = seq
            .next_element()?
            .ok_or_else(|| de::Error::invalid_length(3, &self))?;
          Ok(GapInfo {
            reason,
            from_timestamp,
            to_timestamp,
            missed_count,
          })
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
          let mut reason: Option<GapReason> = None;
          let mut from_timestamp: Option<Option<Timestamp>> = None;
          let mut to_timestamp: Option<Option<Timestamp>> = None;
          let mut missed_count: Option<Option<u64>> = None;

          while let Some(key) = map.next_key::<Field>()? {
            match key {
              Field::Reason => {
                if reason.is_some() {
                  return Err(de::Error::duplicate_field("reason"));
                }
                reason = Some(map.next_value()?);
              }
              Field::FromTimestamp => {
                if from_timestamp.is_some() {
                  return Err(de::Error::duplicate_field("from_timestamp"));
                }
                from_timestamp = Some(map.next_value()?);
              }
              Field::ToTimestamp => {
                if to_timestamp.is_some() {
                  return Err(de::Error::duplicate_field("to_timestamp"));
                }
                to_timestamp = Some(map.next_value()?);
              }
              Field::MissedCount => {
                if missed_count.is_some() {
                  return Err(de::Error::duplicate_field("missed_count"));
                }
                missed_count = Some(map.next_value()?);
              }
              Field::Ignore => {
                let _ = map.next_value::<IgnoredAny>()?;
              }
            }
          }

          let reason = reason.ok_or_else(|| de::Error::missing_field("reason"))?;
          Ok(GapInfo {
            reason,
            from_timestamp: from_timestamp.flatten(),
            to_timestamp: to_timestamp.flatten(),
            missed_count: missed_count.flatten(),
          })
        }
      }

      deserializer.deserialize_struct("GapInfo", GAP_INFO_FIELDS, GapInfoVisitor)
    }
  }

  const CONTINUITY_VARIANTS: &[&str] = &["EpochReset", "Gap", "SnapshotResync", "Rollback"];

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl<C: Serialize> Serialize for ContinuityEvent<C> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      match self {
        Self::EpochReset => serializer.serialize_unit_variant("ContinuityEvent", 0, "EpochReset"),
        Self::Gap(info) => serializer.serialize_newtype_variant("ContinuityEvent", 1, "Gap", info),
        Self::SnapshotResync => {
          serializer.serialize_unit_variant("ContinuityEvent", 2, "SnapshotResync")
        }
        Self::Rollback(checkpoint) => {
          serializer.serialize_newtype_variant("ContinuityEvent", 3, "Rollback", checkpoint)
        }
      }
    }
  }

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl<'de, C: Deserialize<'de>> Deserialize<'de> for ContinuityEvent<C> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      enum Variant {
        EpochReset,
        Gap,
        SnapshotResync,
        Rollback,
      }

      impl<'de> Deserialize<'de> for Variant {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
          struct VariantVisitor;

          impl Visitor<'_> for VariantVisitor {
            type Value = Variant;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
              formatter.write_str("variant identifier for ContinuityEvent")
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
              match value {
                0 => Ok(Variant::EpochReset),
                1 => Ok(Variant::Gap),
                2 => Ok(Variant::SnapshotResync),
                3 => Ok(Variant::Rollback),
                other => Err(E::invalid_value(
                  de::Unexpected::Unsigned(other),
                  &"variant index 0 <= i < 4",
                )),
              }
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
              match value {
                "EpochReset" => Ok(Variant::EpochReset),
                "Gap" => Ok(Variant::Gap),
                "SnapshotResync" => Ok(Variant::SnapshotResync),
                "Rollback" => Ok(Variant::Rollback),
                other => Err(E::unknown_variant(other, CONTINUITY_VARIANTS)),
              }
            }

            fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
              match value {
                b"EpochReset" => Ok(Variant::EpochReset),
                b"Gap" => Ok(Variant::Gap),
                b"SnapshotResync" => Ok(Variant::SnapshotResync),
                b"Rollback" => Ok(Variant::Rollback),
                other => {
                  let text = core::str::from_utf8(other)
                    .map_err(|_| E::invalid_value(de::Unexpected::Bytes(other), &self))?;
                  Err(E::unknown_variant(text, CONTINUITY_VARIANTS))
                }
              }
            }
          }

          deserializer.deserialize_identifier(VariantVisitor)
        }
      }

      struct EventVisitor<C>(PhantomData<C>);

      impl<'de, C: Deserialize<'de>> Visitor<'de> for EventVisitor<C> {
        type Value = ContinuityEvent<C>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
          formatter.write_str("enum ContinuityEvent")
        }

        fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
          let (variant, access) = data.variant::<Variant>()?;
          match variant {
            Variant::EpochReset => {
              access.unit_variant()?;
              Ok(ContinuityEvent::EpochReset)
            }
            Variant::Gap => access
              .newtype_variant::<GapInfo>()
              .map(ContinuityEvent::Gap),
            Variant::SnapshotResync => {
              access.unit_variant()?;
              Ok(ContinuityEvent::SnapshotResync)
            }
            Variant::Rollback => access.newtype_variant::<C>().map(ContinuityEvent::Rollback),
          }
        }
      }

      deserializer.deserialize_enum(
        "ContinuityEvent",
        CONTINUITY_VARIANTS,
        EventVisitor(PhantomData),
      )
    }
  }

  const SOURCE_ITEM_VARIANTS: &[&str] = &["Event", "Continuity"];

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl<C: Serialize, E: Serialize> Serialize for SourceItem<C, E> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      match self {
        Self::Event(envelope) => {
          serializer.serialize_newtype_variant("SourceItem", 0, "Event", envelope)
        }
        Self::Continuity(event) => {
          serializer.serialize_newtype_variant("SourceItem", 1, "Continuity", event)
        }
      }
    }
  }

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl<'de, C: Deserialize<'de>, E: Deserialize<'de>> Deserialize<'de> for SourceItem<C, E> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      enum Variant {
        Event,
        Continuity,
      }

      impl<'de> Deserialize<'de> for Variant {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
          struct VariantVisitor;

          impl Visitor<'_> for VariantVisitor {
            type Value = Variant;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
              formatter.write_str("variant identifier for SourceItem")
            }

            fn visit_u64<E2: de::Error>(self, value: u64) -> Result<Self::Value, E2> {
              match value {
                0 => Ok(Variant::Event),
                1 => Ok(Variant::Continuity),
                other => Err(E2::invalid_value(
                  de::Unexpected::Unsigned(other),
                  &"variant index 0 <= i < 2",
                )),
              }
            }

            fn visit_str<E2: de::Error>(self, value: &str) -> Result<Self::Value, E2> {
              match value {
                "Event" => Ok(Variant::Event),
                "Continuity" => Ok(Variant::Continuity),
                other => Err(E2::unknown_variant(other, SOURCE_ITEM_VARIANTS)),
              }
            }

            fn visit_bytes<E2: de::Error>(self, value: &[u8]) -> Result<Self::Value, E2> {
              match value {
                b"Event" => Ok(Variant::Event),
                b"Continuity" => Ok(Variant::Continuity),
                other => {
                  let text = core::str::from_utf8(other)
                    .map_err(|_| E2::invalid_value(de::Unexpected::Bytes(other), &self))?;
                  Err(E2::unknown_variant(text, SOURCE_ITEM_VARIANTS))
                }
              }
            }
          }

          deserializer.deserialize_identifier(VariantVisitor)
        }
      }

      struct ItemVisitor<C, E>(PhantomData<(C, E)>);

      impl<'de, C: Deserialize<'de>, E: Deserialize<'de>> Visitor<'de> for ItemVisitor<C, E> {
        type Value = SourceItem<C, E>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
          formatter.write_str("enum SourceItem")
        }

        fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
          let (variant, access) = data.variant::<Variant>()?;
          match variant {
            Variant::Event => access
              .newtype_variant::<EventEnvelope<C, E>>()
              .map(SourceItem::Event),
            Variant::Continuity => access
              .newtype_variant::<ContinuityEvent<C>>()
              .map(SourceItem::Continuity),
          }
        }
      }

      deserializer.deserialize_enum("SourceItem", SOURCE_ITEM_VARIANTS, ItemVisitor(PhantomData))
    }
  }

  const VENUE_BRANCH_VARIANTS: &[&str] = &["Left", "Right"];

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl<L: Serialize, R: Serialize> Serialize for VenueBranch<L, R> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      match self {
        Self::Left(left) => serializer.serialize_newtype_variant("VenueBranch", 0, "Left", left),
        Self::Right(right) => {
          serializer.serialize_newtype_variant("VenueBranch", 1, "Right", right)
        }
      }
    }
  }

  #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
  impl<'de, L: Deserialize<'de>, R: Deserialize<'de>> Deserialize<'de> for VenueBranch<L, R> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      enum Variant {
        Left,
        Right,
      }

      impl<'de> Deserialize<'de> for Variant {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
          struct VariantVisitor;

          impl Visitor<'_> for VariantVisitor {
            type Value = Variant;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
              formatter.write_str("variant identifier for VenueBranch")
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
              match value {
                0 => Ok(Variant::Left),
                1 => Ok(Variant::Right),
                other => Err(E::invalid_value(
                  de::Unexpected::Unsigned(other),
                  &"variant index 0 <= i < 2",
                )),
              }
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
              match value {
                "Left" => Ok(Variant::Left),
                "Right" => Ok(Variant::Right),
                other => Err(E::unknown_variant(other, VENUE_BRANCH_VARIANTS)),
              }
            }

            fn visit_bytes<E: de::Error>(self, value: &[u8]) -> Result<Self::Value, E> {
              match value {
                b"Left" => Ok(Variant::Left),
                b"Right" => Ok(Variant::Right),
                other => {
                  let text = core::str::from_utf8(other)
                    .map_err(|_| E::invalid_value(de::Unexpected::Bytes(other), &self))?;
                  Err(E::unknown_variant(text, VENUE_BRANCH_VARIANTS))
                }
              }
            }
          }

          deserializer.deserialize_identifier(VariantVisitor)
        }
      }

      struct BranchVisitor<L, R>(PhantomData<(L, R)>);

      impl<'de, L: Deserialize<'de>, R: Deserialize<'de>> Visitor<'de> for BranchVisitor<L, R> {
        type Value = VenueBranch<L, R>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
          formatter.write_str("enum VenueBranch")
        }

        fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<Self::Value, A::Error> {
          let (variant, access) = data.variant::<Variant>()?;
          match variant {
            Variant::Left => access.newtype_variant::<L>().map(VenueBranch::Left),
            Variant::Right => access.newtype_variant::<R>().map(VenueBranch::Right),
          }
        }
      }

      deserializer.deserialize_enum(
        "VenueBranch",
        VENUE_BRANCH_VARIANTS,
        BranchVisitor(PhantomData),
      )
    }
  }
}

#[cfg(test)]
mod tests;
