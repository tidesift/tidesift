//! Const-validated durable identifiers for tables, columns, fields, and pipelines.
//!
//! Persistent schema and checkpoint names must never rely on Rust's `TypeId` or
//! `core::any::type_name`, which are unstable across compiler versions and module refactors.
//! The newtypes in this module validate identifier syntax at compile time for static literals
//! and at construction/deserialization time for runtime values.

use core::{borrow::Borrow, fmt};

/// Position and byte value of a disallowed character inside a durable identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InvalidByte {
  index: usize,
  byte: u8,
}

impl InvalidByte {
  /// Returns the zero-based byte offset of the invalid character.
  #[inline]
  pub const fn index(&self) -> usize {
    self.index
  }

  /// Returns the offending raw byte value.
  #[inline]
  pub const fn byte(&self) -> u8 {
    self.byte
  }
}

/// Error returned when a durable identifier fails validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvalidNameError {
  /// The identifier string was empty.
  Empty,
  /// The leading byte was not permitted to start this identifier kind.
  InvalidStart(u8),
  /// A subsequent byte was not permitted in this identifier kind.
  InvalidByte(InvalidByte),
}

impl fmt::Display for InvalidNameError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Empty => f.write_str("identifier must not be empty"),
      Self::InvalidStart(byte) => {
        write!(f, "identifier starts with invalid byte 0x{byte:02x}")
      }
      Self::InvalidByte(info) => {
        write!(
          f,
          "identifier contains invalid byte 0x{:02x} at index {}",
          info.byte, info.index
        )
      }
    }
  }
}

impl core::error::Error for InvalidNameError {}

const fn is_ident_start(byte: u8) -> bool {
  byte.is_ascii_alphabetic() || byte == b'_'
}

const fn is_sql_ident_continue(byte: u8) -> bool {
  byte.is_ascii_alphanumeric() || byte == b'_'
}

const fn is_pipeline_ident_continue(byte: u8) -> bool {
  byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

const fn validate_sql_ident(raw: &str) -> Result<(), InvalidNameError> {
  let bytes = raw.as_bytes();
  if bytes.is_empty() {
    return Err(InvalidNameError::Empty);
  }
  if !is_ident_start(bytes[0]) {
    return Err(InvalidNameError::InvalidStart(bytes[0]));
  }
  let mut index = 1;
  while index < bytes.len() {
    if !is_sql_ident_continue(bytes[index]) {
      return Err(InvalidNameError::InvalidByte(InvalidByte {
        index,
        byte: bytes[index],
      }));
    }
    index += 1;
  }
  Ok(())
}

const fn validate_pipeline_ident(raw: &str) -> Result<(), InvalidNameError> {
  let bytes = raw.as_bytes();
  if bytes.is_empty() {
    return Err(InvalidNameError::Empty);
  }
  if !is_ident_start(bytes[0]) {
    return Err(InvalidNameError::InvalidStart(bytes[0]));
  }
  let mut index = 1;
  while index < bytes.len() {
    if !is_pipeline_ident_continue(bytes[index]) {
      return Err(InvalidNameError::InvalidByte(InvalidByte {
        index,
        byte: bytes[index],
      }));
    }
    index += 1;
  }
  Ok(())
}

macro_rules! define_durable_name {
  (
    $(#[$meta:meta])*
    pub struct $name:ident,
    validator = $validate:path,
    label = $label:literal,
    panic_msg = $panic_msg:literal
  ) => {
    $(#[$meta])*
    #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct $name {
      inner: cower::Cow<'static, str>,
    }

    impl $name {
      /// Constructs a validated identifier from a `'static` string literal in `const` contexts.
      ///
      /// # Panics
      ///
      /// Panics if `raw` does not satisfy the identifier grammar for this type.
      #[inline]
      pub const fn new(raw: &'static str) -> Self {
        if $validate(raw).is_err() {
          panic!($panic_msg);
        }
        Self {
          inner: cower::Cow::<str>::from_static(raw),
        }
      }

      /// Fallibly constructs a validated identifier from a `'static` string in `const` contexts.
      ///
      /// # Errors
      ///
      /// Returns [`InvalidNameError`] if `raw` violates the identifier grammar.
      #[inline]
      pub const fn try_from_static(raw: &'static str) -> Result<Self, InvalidNameError> {
        match $validate(raw) {
          Ok(()) => Ok(Self {
            inner: cower::Cow::<str>::from_static(raw),
          }),
          Err(err) => Err(err),
        }
      }

      /// Fallibly constructs a validated identifier from a borrowed string slice.
      ///
      /// Validation runs before any heap allocation.
      ///
      /// # Errors
      ///
      /// Returns [`InvalidNameError`] if `raw` violates the identifier grammar.
      #[cfg(any(feature = "std", feature = "alloc"))]
      #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
      pub fn try_from_str(raw: &str) -> Result<Self, InvalidNameError> {
        $validate(raw)?;
        Ok(Self {
          inner: cower::Cow::<str>::owned(std::string::String::from(raw)),
        })
      }

      /// Fallibly constructs a validated identifier by taking ownership of a `String`.
      ///
      /// # Errors
      ///
      /// Returns [`InvalidNameError`] if `raw` violates the identifier grammar.
      #[cfg(any(feature = "std", feature = "alloc"))]
      #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
      pub fn try_from_owned(raw: std::string::String) -> Result<Self, InvalidNameError> {
        $validate(&raw)?;
        Ok(Self {
          inner: cower::Cow::<str>::owned(raw),
        })
      }

      /// Returns the validated identifier string slice.
      #[inline]
      pub fn as_str(&self) -> &str {
        self.inner.as_ref()
      }
    }

    impl fmt::Debug for $name {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple(stringify!($name)).field(&self.as_str()).finish()
      }
    }

    impl fmt::Display for $name {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
      }
    }

    impl AsRef<str> for $name {
      #[inline]
      fn as_ref(&self) -> &str {
        self.as_str()
      }
    }

    impl Borrow<str> for $name {
      #[inline]
      fn borrow(&self) -> &str {
        self.as_str()
      }
    }

    impl PartialEq<str> for $name {
      #[inline]
      fn eq(&self, other: &str) -> bool {
        self.as_str() == other
      }
    }

    impl PartialEq<&str> for $name {
      #[inline]
      fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
      }
    }

    impl PartialEq<$name> for str {
      #[inline]
      fn eq(&self, other: &$name) -> bool {
        self == other.as_str()
      }
    }

    impl PartialEq<$name> for &str {
      #[inline]
      fn eq(&self, other: &$name) -> bool {
        *self == other.as_str()
      }
    }

    impl TryFrom<&'static str> for $name {
      type Error = InvalidNameError;

      #[inline]
      fn try_from(value: &'static str) -> Result<Self, Self::Error> {
        Self::try_from_static(value)
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
    impl TryFrom<std::string::String> for $name {
      type Error = InvalidNameError;

      #[inline]
      fn try_from(value: std::string::String) -> Result<Self, Self::Error> {
        Self::try_from_owned(value)
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
    impl core::str::FromStr for $name {
      type Err = InvalidNameError;

      #[inline]
      fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from_str(s)
      }
    }

    #[cfg(feature = "serde")]
    #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
    impl serde::Serialize for $name {
      fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
      }
    }

    #[cfg(all(feature = "serde", any(feature = "std", feature = "alloc")))]
    #[cfg_attr(
      docsrs,
      doc(cfg(all(feature = "serde", any(feature = "std", feature = "alloc"))))
    )]
    impl<'de> serde::Deserialize<'de> for $name {
      fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct NameVisitor;

        impl serde::de::Visitor<'_> for NameVisitor {
          type Value = $name;

          fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str($label)
          }

          fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
            $name::try_from_str(value).map_err(E::custom)
          }

          fn visit_string<E: serde::de::Error>(
            self,
            value: std::string::String,
          ) -> Result<Self::Value, E> {
            $name::try_from_owned(value).map_err(E::custom)
          }
        }

        deserializer.deserialize_str(NameVisitor)
      }
    }
  };
}

define_durable_name!(
  /// Durable, const-validated table or dataset identifier.
  ///
  /// Must be non-empty, start with an ASCII letter or `_`, and contain only ASCII letters,
  /// digits, and `_`.
  pub struct TableName,
  validator = validate_sql_ident,
  label = "a valid table name ([A-Za-z_][A-Za-z0-9_]*)",
  panic_msg = "invalid table name: expected non-empty [A-Za-z_][A-Za-z0-9_]*"
);

define_durable_name!(
  /// Durable, const-validated column identifier.
  ///
  /// Must be non-empty, start with an ASCII letter or `_`, and contain only ASCII letters,
  /// digits, and `_`.
  pub struct ColumnName,
  validator = validate_sql_ident,
  label = "a valid column name ([A-Za-z_][A-Za-z0-9_]*)",
  panic_msg = "invalid column name: expected non-empty [A-Za-z_][A-Za-z0-9_]*"
);

define_durable_name!(
  /// Durable, const-validated field identifier for structured records and query paths.
  ///
  /// Must be non-empty, start with an ASCII letter or `_`, and contain only ASCII letters,
  /// digits, and `_`.
  pub struct FieldName,
  validator = validate_sql_ident,
  label = "a valid field name ([A-Za-z_][A-Za-z0-9_]*)",
  panic_msg = "invalid field name: expected non-empty [A-Za-z_][A-Za-z0-9_]*"
);

define_durable_name!(
  /// Durable, const-validated pipeline identifier used to namespace checkpoints and state.
  ///
  /// Must be non-empty, start with an ASCII letter or `_`, and contain only ASCII letters,
  /// digits, `_`, and `-`.
  pub struct PipelineName,
  validator = validate_pipeline_ident,
  label = "a valid pipeline name ([A-Za-z_][A-Za-z0-9_-]*)",
  panic_msg = "invalid pipeline name: expected non-empty [A-Za-z_][A-Za-z0-9_-]*"
);

#[cfg(test)]
mod tests;
