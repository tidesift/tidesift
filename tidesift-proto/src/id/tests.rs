use core::cell::Cell;

use super::*;

struct NumericFill {
  trade_id: u64,
}

impl Identifiable for NumericFill {
  type Id = u64;
  type IdBorrow = u64;
  type IdPolicy = ClonePolicy;

  fn id(&self) -> &Self::Id {
    &self.trade_id
  }
}

struct HashFill {
  hash: [u8; 16],
}

impl Identifiable for HashFill {
  type Id = [u8; 16];
  type IdBorrow = [u8; 16];
  type IdPolicy = ClonePolicy;

  fn id(&self) -> &Self::Id {
    &self.hash
  }
}

// Deliberately !Send, !Sync, !Debug, and non-'static to prove Identifiable does not impose them.
struct LocalEntity<'a> {
  id: u64,
  _not_sync: Cell<&'a u8>,
}

impl Identifiable for LocalEntity<'_> {
  type Id = u64;
  type IdBorrow = u64;
  type IdPolicy = ClonePolicy;

  fn id(&self) -> &Self::Id {
    &self.id
  }
}

#[test]
fn clone_policy_supports_copy_ids_without_alloc() {
  fn assert_copy<T: Copy>() {}
  assert_copy::<IdCow<'_, NumericFill>>();
  assert_copy::<IdCow<'_, HashFill>>();

  let fill = NumericFill { trade_id: 42 };
  let cow: IdCow<'_, NumericFill> = cower::Cow::borrowed(fill.id());
  assert!(cow.is_borrowed());
  assert_eq!(*cow.as_ref(), 42);
  assert_eq!(cow.into_owned(), 42);

  let mut mutable: IdCow<'_, NumericFill> = cower::Cow::borrowed(fill.id());
  *mutable.to_mut() += 8;
  assert!(mutable.is_owned());
  assert_eq!(mutable.into_owned(), 50);

  let raw_hash = [0xAB; 16];
  let hash_fill = HashFill { hash: raw_hash };
  let hash_cow: IdCow<'_, HashFill> = cower::Cow::borrowed(hash_fill.id());
  assert_eq!(hash_cow.into_owned(), raw_hash);
}

#[test]
fn clone_storage_accessors_and_cloning() {
  let base = 7u64;
  let borrowed = CloneStorage::borrowed(&base);
  assert!(borrowed.is_borrowed());
  assert!(!borrowed.is_owned());
  assert_eq!(*borrowed, 7);
  assert_eq!(std::format!("{borrowed}"), "7");
  assert_eq!(std::format!("{borrowed:?}"), "7");

  let owned = CloneStorage::owned(9u64);
  assert!(owned.is_owned());
  assert!(!owned.is_borrowed());
  assert!(borrowed < owned);

  let mut target = CloneStorage::owned(1u64);
  target.clone_from(&owned);
  assert_eq!(*target, 9);
  target.clone_from(&borrowed);
  assert!(target.is_borrowed());
  assert_eq!(*target, 7);
}

#[test]
fn identifiable_does_not_require_send_sync_debug_or_static() {
  let local = 99u8;
  let entity = LocalEntity {
    id: 123,
    _not_sync: Cell::new(&local),
  };
  assert_eq!(*entity.id(), 123);
}

#[test]
fn static_policy_works_in_core_tier() {
  struct StaticNamed {
    symbol: &'static str,
  }

  impl Identifiable for StaticNamed {
    type Id = &'static str;
    type IdBorrow = str;
    type IdPolicy = cower::StaticPolicy;

    fn id(&self) -> &Self::Id {
      &self.symbol
    }
  }

  let item = StaticNamed { symbol: "BTC-USD" };
  let borrowed: IdCow<'_, StaticNamed> = cower::Cow::borrowed(*item.id());
  assert_eq!(borrowed.as_ref(), "BTC-USD");
  assert_eq!(borrowed.into_owned(), "BTC-USD");
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn default_policy_supports_string_and_bytes_ids() {
  struct Order {
    order_id: std::string::String,
  }

  impl Identifiable for Order {
    type Id = std::string::String;
    type IdBorrow = str;
    type IdPolicy = cower::DefaultPolicy;

    fn id(&self) -> &Self::Id {
      &self.order_id
    }
  }

  struct RawKeyEntity {
    key: std::vec::Vec<u8>,
  }

  impl Identifiable for RawKeyEntity {
    type Id = std::vec::Vec<u8>;
    type IdBorrow = [u8];
    type IdPolicy = cower::DefaultPolicy;

    fn id(&self) -> &Self::Id {
      &self.key
    }
  }

  let order = Order {
    order_id: std::string::String::from("ord-001"),
  };
  let borrowed: IdCow<'_, Order> = cower::Cow::borrowed(order.id().as_str());
  assert!(borrowed.is_borrowed());
  assert_eq!(borrowed.as_ref(), "ord-001");
  assert_eq!(borrowed.into_owned(), "ord-001");

  let raw = RawKeyEntity {
    key: std::vec![1, 2, 3],
  };
  let key_cow: IdCow<'_, RawKeyEntity> = cower::Cow::borrowed(raw.id().as_slice());
  assert_eq!(key_cow.into_owned(), std::vec![1, 2, 3]);
}
