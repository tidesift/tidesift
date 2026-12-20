//! Entity identity abstraction backed by `cower` ownership policies.
//!
//! [`Identifiable`] decouples an entity's owned identifier ([`Identifiable::Id`]) from its
//! borrowed lookup view ([`Identifiable::IdBorrow`]) through `cower::ToOwned`, working uniformly
//! across pure `#![no_std]` fixed-size identifiers (via [`ClonePolicy`]) and heap-backed
//! identifiers such as `String`/`str` or `Vec<u8>`/`[u8]` (via `cower::DefaultPolicy` when `alloc`
//! or `std` is enabled).

use core::{
  borrow::Borrow,
  cmp::Ordering,
  fmt,
  hash::{Hash, Hasher},
  num::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroIsize, NonZeroU8,
    NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU128, NonZeroUsize,
  },
  ops::Deref,
};

use crate::{
  name::{ColumnName, FieldName, PipelineName, TableName},
  time::{Timestamp, civil},
};

/// Contract for entities carrying a strongly typed primary identifier.
///
/// This trait deliberately imposes no `Send`, `Sync`, `Debug`, or `'static` bounds; callers
/// requiring those capabilities should add them at the boundary that needs them.
pub trait Identifiable {
  /// Owned identifier stored by the entity.
  type Id: Borrow<Self::IdBorrow> + Clone + Eq + Hash + Ord;

  /// Borrowed view of the identifier used for zero-allocation lookups.
  type IdBorrow: ?Sized + cower::ToOwned<Self::IdPolicy, Owned = Self::Id> + Eq + Hash + Ord;

  /// `cower` ownership policy connecting [`Self::IdBorrow`] to [`Self::Id`].
  type IdPolicy: ?Sized;

  /// Returns a shared reference to the entity's owned identifier.
  fn id(&self) -> &Self::Id;
}

/// Borrowed-or-owned identifier for an [`Identifiable`] entity, using its declared `cower` policy.
pub type IdCow<'a, T> =
  cower::Cow<'a, <T as Identifiable>::IdBorrow, <T as Identifiable>::IdPolicy>;

/// Zero-allocation `cower` policy for sized `Clone` (and `Copy`) identifiers such as integers,
/// fixed byte arrays (`[u8; 16]`), tuples, timestamps, and durable names.
///
/// Unlike `cower::DefaultPolicy`, which does not blanket-implement `ToOwned` for arbitrary
/// `Clone` types when neither `std` nor `alloc` is enabled, `ClonePolicy` works in every feature
/// tier with zero heap allocation and supports infallible `Cow::into_owned` and `Cow::to_mut` via
/// [`CloneStorage`].
///
/// Built-in implementations cover all integer and `NonZero*` primitives, `bool`, `char`, fixed
/// arrays `[T; N]`, 2- and 3-tuples, `Timestamp`, `civil::Date`, `civil::DateTime`, and the
/// durable name types in [`crate::name`]. Downstream crates defining custom sized ID structs can
/// implement `cower::ToOwned<ClonePolicy>` directly using [`CloneStorage`] as `Storage<'a>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClonePolicy {}

enum CloneRepr<'a, T> {
  Borrowed(&'a T),
  Owned(T),
}

impl<T: Copy> Copy for CloneRepr<'_, T> {}

impl<T: Clone> Clone for CloneRepr<'_, T> {
  #[inline]
  fn clone(&self) -> Self {
    match self {
      Self::Borrowed(value) => Self::Borrowed(*value),
      Self::Owned(value) => Self::Owned(value.clone()),
    }
  }

  #[inline]
  fn clone_from(&mut self, source: &Self) {
    match (self, source) {
      (Self::Owned(target), Self::Owned(src)) => target.clone_from(src),
      (target, src) => *target = src.clone(),
    }
  }
}

/// Backing storage for [`ClonePolicy`].
///
/// Holds either a shared borrow `&'a T` or an owned `T`, implementing [`cower::CowStorage`] and
/// [`cower::OwnedStorage`] directly via [`Clone`] without requiring `T: From<&T>` or heap
/// allocation.
pub struct CloneStorage<'a, T> {
  inner: CloneRepr<'a, T>,
}

impl<'a, T> CloneStorage<'a, T> {
  /// Wraps a borrowed value without cloning.
  #[inline]
  pub const fn borrowed(value: &'a T) -> Self {
    Self {
      inner: CloneRepr::Borrowed(value),
    }
  }

  /// Wraps an owned value.
  #[inline]
  pub const fn owned(value: T) -> Self {
    Self {
      inner: CloneRepr::Owned(value),
    }
  }

  /// Returns `true` if this storage currently holds a borrowed reference.
  #[inline]
  pub const fn is_borrowed(&self) -> bool {
    matches!(self.inner, CloneRepr::Borrowed(_))
  }

  /// Returns `true` if this storage currently holds an owned value.
  #[inline]
  pub const fn is_owned(&self) -> bool {
    matches!(self.inner, CloneRepr::Owned(_))
  }
}

impl<T> Deref for CloneStorage<'_, T> {
  type Target = T;

  #[inline]
  fn deref(&self) -> &Self::Target {
    match &self.inner {
      CloneRepr::Borrowed(value) => value,
      CloneRepr::Owned(value) => value,
    }
  }
}

impl<T> AsRef<T> for CloneStorage<'_, T> {
  #[inline]
  fn as_ref(&self) -> &T {
    self
  }
}

impl<T> Borrow<T> for CloneStorage<'_, T> {
  #[inline]
  fn borrow(&self) -> &T {
    self
  }
}

impl<T: Copy> Copy for CloneStorage<'_, T> {}

impl<T: Clone> Clone for CloneStorage<'_, T> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
    }
  }

  #[inline]
  fn clone_from(&mut self, source: &Self) {
    self.inner.clone_from(&source.inner);
  }
}

impl<T: fmt::Debug> fmt::Debug for CloneStorage<'_, T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(&**self, f)
  }
}

impl<T: fmt::Display> fmt::Display for CloneStorage<'_, T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(&**self, f)
  }
}

impl<T: PartialEq> PartialEq for CloneStorage<'_, T> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    (**self).eq(&**other)
  }
}

impl<T: Eq> Eq for CloneStorage<'_, T> {}

impl<T: PartialOrd> PartialOrd for CloneStorage<'_, T> {
  #[inline]
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    (**self).partial_cmp(&**other)
  }
}

impl<T: Ord> Ord for CloneStorage<'_, T> {
  #[inline]
  fn cmp(&self, other: &Self) -> Ordering {
    (**self).cmp(&**other)
  }
}

impl<T: Hash> Hash for CloneStorage<'_, T> {
  #[inline]
  fn hash<H: Hasher>(&self, state: &mut H) {
    (**self).hash(state);
  }
}

macro_rules! impl_clone_policy_copy {
  ($($ty:ty),* $(,)?) => {
    $(
      impl cower::ToOwned<ClonePolicy> for $ty {
        type Owned = Self;
        type Storage<'a> = CloneStorage<'a, Self>;

        #[inline]
        fn to_owned<'a>(&'a self) -> Self::Owned
        where
          Self::Owned: From<&'a Self>,
        {
          *self
        }

        #[inline]
        fn clone_into<'a>(&'a self, target: &mut Self::Owned)
        where
          Self::Owned: From<&'a Self>,
        {
          *target = *self;
        }
      }
    )*
  };
}

macro_rules! impl_clone_policy_clone {
  ($($ty:ty),* $(,)?) => {
    $(
      impl cower::ToOwned<ClonePolicy> for $ty {
        type Owned = Self;
        type Storage<'a> = CloneStorage<'a, Self>;

        #[inline]
        fn to_owned<'a>(&'a self) -> Self::Owned
        where
          Self::Owned: From<&'a Self>,
        {
          self.clone()
        }

        #[inline]
        fn clone_into<'a>(&'a self, target: &mut Self::Owned)
        where
          Self::Owned: From<&'a Self>,
        {
          target.clone_from(self);
        }
      }
    )*
  };
}

impl_clone_policy_copy!(
  bool,
  char,
  u8,
  u16,
  u32,
  u64,
  u128,
  usize,
  i8,
  i16,
  i32,
  i64,
  i128,
  isize,
  NonZeroU8,
  NonZeroU16,
  NonZeroU32,
  NonZeroU64,
  NonZeroU128,
  NonZeroUsize,
  NonZeroI8,
  NonZeroI16,
  NonZeroI32,
  NonZeroI64,
  NonZeroI128,
  NonZeroIsize,
  Timestamp,
  civil::Date,
  civil::DateTime,
);

impl_clone_policy_clone!(TableName, ColumnName, FieldName, PipelineName);

impl<T: Clone, const N: usize> cower::ToOwned<ClonePolicy> for [T; N] {
  type Owned = Self;
  type Storage<'a>
    = CloneStorage<'a, Self>
  where
    Self: 'a;

  #[inline]
  fn to_owned<'a>(&'a self) -> Self::Owned
  where
    Self::Owned: From<&'a Self>,
  {
    self.clone()
  }

  #[inline]
  fn clone_into<'a>(&'a self, target: &mut Self::Owned)
  where
    Self::Owned: From<&'a Self>,
  {
    target.clone_from(self);
  }
}

impl<A: Clone, B: Clone> cower::ToOwned<ClonePolicy> for (A, B) {
  type Owned = Self;
  type Storage<'a>
    = CloneStorage<'a, Self>
  where
    Self: 'a;

  #[inline]
  fn to_owned<'a>(&'a self) -> Self::Owned
  where
    Self::Owned: From<&'a Self>,
  {
    self.clone()
  }

  #[inline]
  fn clone_into<'a>(&'a self, target: &mut Self::Owned)
  where
    Self::Owned: From<&'a Self>,
  {
    target.clone_from(self);
  }
}

impl<A: Clone, B: Clone, C: Clone> cower::ToOwned<ClonePolicy> for (A, B, C) {
  type Owned = Self;
  type Storage<'a>
    = CloneStorage<'a, Self>
  where
    Self: 'a;

  #[inline]
  fn to_owned<'a>(&'a self) -> Self::Owned
  where
    Self::Owned: From<&'a Self>,
  {
    self.clone()
  }

  #[inline]
  fn clone_into<'a>(&'a self, target: &mut Self::Owned)
  where
    Self::Owned: From<&'a Self>,
  {
    target.clone_from(self);
  }
}

impl<'a, T> cower::CowStorage<'a, T, ClonePolicy> for CloneStorage<'a, T>
where
  T: Clone + cower::ToOwned<ClonePolicy, Owned = T> + 'a,
{
  #[inline]
  fn borrowed(value: &'a T) -> Self {
    Self::borrowed(value)
  }

  #[inline]
  fn owned(value: T) -> Self {
    Self::owned(value)
  }

  #[inline]
  fn into_repr(self) -> cower::CowRepr<'a, T, ClonePolicy> {
    match self.inner {
      CloneRepr::Borrowed(value) => cower::CowRepr::Borrowed(value),
      CloneRepr::Owned(value) => cower::CowRepr::Owned(value),
    }
  }

  #[inline]
  fn as_borrowed(&self) -> Option<&'a T> {
    match self.inner {
      CloneRepr::Borrowed(value) => Some(value),
      CloneRepr::Owned(_) => None,
    }
  }

  #[inline]
  fn as_owned(&self) -> Option<&T> {
    match &self.inner {
      CloneRepr::Owned(value) => Some(value),
      CloneRepr::Borrowed(_) => None,
    }
  }

  #[inline]
  fn as_owned_mut(&mut self) -> Option<&mut T> {
    match &mut self.inner {
      CloneRepr::Owned(value) => Some(value),
      CloneRepr::Borrowed(_) => None,
    }
  }
}

impl<'a, T> cower::OwnedStorage<'a, T, ClonePolicy> for CloneStorage<'a, T>
where
  T: Clone + cower::ToOwned<ClonePolicy, Owned = T> + 'a,
{
  #[inline]
  fn into_owned(self) -> T {
    match self.inner {
      CloneRepr::Borrowed(value) => value.clone(),
      CloneRepr::Owned(value) => value,
    }
  }

  #[inline]
  fn to_mut(&mut self) -> &mut T {
    if let CloneRepr::Borrowed(value) = self.inner {
      self.inner = CloneRepr::Owned(value.clone());
    }
    match &mut self.inner {
      CloneRepr::Owned(value) => value,
      CloneRepr::Borrowed(_) => unreachable!(),
    }
  }
}

#[cfg(test)]
mod tests;
