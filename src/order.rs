//! Which of two keys stands first, and when two are the same.
//!
//! Three traits, each of which adds one thing to the one before:
//!
//! - [`Equivalentor`]: whether two keys are the same to one who reads;
//! - [`Comparator`]: how two keys stand to each other;
//! - [`Order`]: a comparator of bytes that a file can rely on.
//!
//! A map in memory can take any of them, a store with files takes an [`Order`].

use core::cmp::Ordering;

use equivalent_flipped::{Comparable, Equivalent};

/// Whether two keys are the same to one who reads.
///
/// `K` is what a key is read as: a `&str`, a number, or a view of one's own. `Q` is what one looks
/// for: a key, if nothing else is said.
///
/// Two entries can have different keys that are equivalent. The first of them speaks for all: a
/// search finds it, a walk gives no other one, and if it is a removal, the key is gone. So a key can
/// have a version of its own inside, and whoever reads sees the newest.
///
/// ```
/// use keyway::Equivalentor;
///
/// /// Keys of a name and a time behind it: the name says which key it is.
/// struct SameName;
///
/// impl Equivalentor<(&str, u64)> for SameName {
///   fn equivalent(&self, a: (&str, u64), b: (&str, u64)) -> bool {
///     a.0 == b.0
///   }
/// }
/// ```
///
/// # The contract
///
/// It is an equivalence: a key is equivalent to itself, and if it is to a second one and that to a
/// third, the first is to the third. In the order of a map, **keys that are equivalent stand side by
/// side.** Otherwise a walk gives a key twice, and a search misses it.
pub trait Equivalentor<K, Q = K> {
  /// Returns whether `key` is what one looks for.
  fn equivalent(&self, key: K, query: Q) -> bool;
}

/// How two keys stand to each other, and by [`Equivalentor`] when they are the same.
///
/// It says which entries a map has, and where they stand. An entry with a key that is equal takes the
/// place of the one that is there. Keys can be equal although their bytes differ.
///
/// It can have a state, and it can be chosen while the program runs:
/// `Arc<dyn for<'a> Comparator<&'a [u8]>>` is a comparator too.
///
/// With another `Q` it says how a key stands to something that is no key, so that one can look for that:
/// see [below](#who-knows-how-a-key-stands-to-a-query).
///
/// ```
/// use core::cmp::Ordering;
/// use keyway::{Comparator, Equivalentor};
///
/// /// Names without regard to case.
/// struct NoCase;
///
/// impl Equivalentor<&str> for NoCase {
///   fn equivalent(&self, a: &str, b: &str) -> bool {
///     self.compare(a, b).is_eq()
///   }
/// }
///
/// impl Comparator<&str> for NoCase {
///   fn compare(&self, a: &str, b: &str) -> Ordering {
///     let a = a.chars().flat_map(char::to_lowercase);
///     a.cmp(b.chars().flat_map(char::to_lowercase))
///   }
/// }
/// # assert!(NoCase.equivalent("Ada", "ADA") && NoCase.compare("Ada", "bob").is_lt());
/// ```
///
/// # The contract
///
/// It is a total order, and keys that are equal are equivalent. For a query, the keys that are `Less`
/// stand in front of all others, and those that are `Greater` behind them.
///
/// One that breaks its contract puts entries where nobody finds them. It never leads out of the memory
/// of a map. [`check::comparator`](crate::check::comparator) and [`check::query`](crate::check::query)
/// look for such mistakes.
///
/// # Who knows how a key stands to a query
///
/// **The key,** where one of the orders of this crate is asked: [`Ascend`], [`Descend`] and [`Natural`].
/// They hand the question on by [`Comparable`](crate::Comparable), and `Descend` turns the answer round.
/// So a key can be looked for by everything that it knows how to compare itself with. That it can be
/// compared with a key is a part of this.
///
/// ```
/// use core::cmp::Ordering;
/// use keyway::{Ascend, Comparator, Descend};
///
/// /// A person, by number and name.
/// #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
/// struct Person<'a> {
///   id: u64,
///   name: &'a str,
/// }
///
/// // One can look for the number alone.
/// impl keyway::Equivalent<u64> for Person<'_> {
///   fn equivalent(&self, id: &u64) -> bool {
///     self.id == *id
///   }
/// }
///
/// impl keyway::Comparable<u64> for Person<'_> {
///   fn compare(&self, id: &u64) -> Ordering {
///     self.id.cmp(id)
///   }
/// }
///
/// let ada = Person { id: 7, name: "Ada" };
/// assert_eq!(Ascend.compare(ada, 9_u64), Ordering::Less);
/// assert_eq!(Descend.compare(ada, 9_u64), Ordering::Greater);
/// ```
///
/// **The comparator,** if it is one of one's own. It takes only the queries that it has an
/// implementation for, and never falls back to what the key says: the key knows nothing of its order.
/// Here a number says nothing about where a person stands, so this does not compile:
///
/// ```compile_fail,E0277
/// # use core::cmp::Ordering;
/// # use keyway::{Ascend, Comparator, Equivalentor};
/// # #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
/// # struct Person<'a> {
/// #   id: u64,
/// #   name: &'a str,
/// # }
/// # impl keyway::Equivalent<u64> for Person<'_> {
/// #   fn equivalent(&self, id: &u64) -> bool {
/// #     self.id == *id
/// #   }
/// # }
/// # impl keyway::Comparable<u64> for Person<'_> {
/// #   fn compare(&self, id: &u64) -> Ordering {
/// #     self.id.cmp(id)
/// #   }
/// # }
/// struct ByName;
///
/// impl Equivalentor<Person<'_>> for ByName {
///   fn equivalent(&self, a: Person<'_>, b: Person<'_>) -> bool {
///     a == b
///   }
/// }
///
/// impl Comparator<Person<'_>> for ByName {
///   fn compare(&self, a: Person<'_>, b: Person<'_>) -> Ordering {
///     a.name.cmp(b.name).then(a.id.cmp(&b.id))
///   }
/// }
///
/// fn finds_numbers(order: impl for<'a> Comparator<Person<'a>, u64>) {}
///
/// finds_numbers(Ascend);
/// finds_numbers(ByName);
/// ```
///
/// **Nobody,** because it is for one search only. Then a map takes a closure that says `Less`, `Equal`
/// and `Greater`, as [`slice::binary_search_by`] does.
///
/// A query is passed by value, for each key that it is compared with, so a map wants it to be [`Copy`].
/// One that is not is looked for by reference, and the implementation is for the reference:
/// `impl Comparable<&Query> for Person<'_>`.
pub trait Comparator<K, Q = K>: Equivalentor<K, Q> {
  /// Returns on which side of the query the key stands: `Less` if it is in front.
  fn compare(&self, key: K, query: Q) -> Ordering;
}

/// The order that keys have themselves, by [`Ord`] and [`Eq`], and how they stand to something else, by
/// [`Comparable`](crate::Comparable).
///
/// It is for types whose bytes do not stand in that order. An encoding that is
/// [`ORDERED`](crate::Stored::ORDERED) is much faster, with [`Ascend`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Natural;

/// Which way the keys go, where their order is that of their bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
  /// The smallest key stands first.
  Up,
  /// The largest key stands first.
  Down,
}

/// A [`Comparator`] of bytes that a file can rely on.
///
/// # The contract
///
/// **Two keys are equal, and equivalent, only if they have the same bytes.** A filter, a hash and a
/// prefix ask about bytes, and they have to agree with the order. If `AB` and `ab` are to be one key in
/// a store, bring them into one form before they are written. An order for which they are one key as
/// they stand is a comparator, and a map in memory can take it.
///
/// An order that breaks its contract puts entries where nobody finds them. It never leads out of the
/// memory of a store. [`check::order`](crate::check::order) looks for such mistakes.
pub trait Order: for<'a> Comparator<&'a [u8]> {
  /// The direction, if the order is that of the bytes. Then a store can compare parts of keys by
  /// itself, which is much faster than to ask.
  const BYTES: Option<Direction> = None;

  /// What a file calls this order, in 1 to 255 bytes. A file that names another order is refused.
  ///
  /// Another name is due as soon as two keys change places.
  fn name(&self) -> &str;

  /// A number that never contradicts the order: if `a` stands before `b`, then the number of `a` is
  /// not the larger one. The more often two keys have different numbers, the fewer are compared.
  ///
  /// Without a better answer it is the first eight bytes for an order of the bytes, and 0 for any
  /// other, which decides nothing.
  #[inline]
  fn summary(&self, key: &[u8]) -> u64 {
    match Self::BYTES {
      Some(Direction::Up) => head(key),
      Some(Direction::Down) => !head(key),
      None => 0,
    }
  }

  /// A short key that parts `a` from `b`, where `a` stands before `b`: it stands behind `a`, and not
  /// behind `b`. The index of a table has one for each block.
  ///
  /// Without a better answer it is `b`, whole, unless the order is that of the bytes.
  #[inline]
  fn separator<'k>(&self, a: &'k [u8], b: &'k [u8]) -> &'k [u8] {
    let parted = a.iter().zip(b).take_while(|(a, b)| a == b).count() + 1;
    match Self::BYTES {
      // `b` as far as the first byte that `a` does not have.
      Some(Direction::Up) => b.get(..parted).unwrap_or(b),
      // The same of `a`: it stands behind `a` if it is shorter, because the longer key stands first.
      Some(Direction::Down) => a
        .get(..parted)
        .filter(|short| short.len() < a.len())
        .unwrap_or(b),
      None => b,
    }
  }
}

/// The first eight bytes of a key as a number, with zeros behind its end.
#[inline]
fn head(key: &[u8]) -> u64 {
  if let Some(eight) = key.first_chunk() {
    return u64::from_be_bytes(*eight);
  }
  let mut eight = [0; 8];
  for (to, from) in eight.iter_mut().zip(key) {
    *to = *from;
  }
  u64::from_be_bytes(eight)
}

/// The order of the bytes: the smallest key first.
///
/// As a [`Comparator`] it takes keys of every type and asks them, as [`Natural`] does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ascend;

impl Order for Ascend {
  const BYTES: Option<Direction> = Some(Direction::Up);

  #[inline]
  fn name(&self) -> &str {
    "bytes"
  }
}

/// The order of the bytes, turned round: the largest key first.
///
/// As a [`Comparator`] it takes keys of every type, asks them, and turns the answer round.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Descend;

impl Order for Descend {
  const BYTES: Option<Direction> = Some(Direction::Down);

  #[inline]
  fn name(&self) -> &str {
    "bytes, the largest first"
  }
}

/// The orders that ask the key.
macro_rules! ask_the_key {
  ($($order:ident$(: $turn:ident)?;)+) => {$(
    impl<K: Equivalent<Q>, Q> Equivalentor<K, Q> for $order {
      #[inline]
      fn equivalent(&self, key: K, query: Q) -> bool {
        Equivalent::equivalent(&key, &query)
      }
    }

    impl<K: Comparable<Q>, Q> Comparator<K, Q> for $order {
      #[inline]
      fn compare(&self, key: K, query: Q) -> Ordering {
        Comparable::compare(&key, &query)$(.$turn())?
      }
    }
  )+};
}

ask_the_key! {
  Natural;
  Ascend;
  Descend: reverse;
}

/// A pointer is what it points to. An order that threads share is an `Arc` of one.
macro_rules! pointers {
  ($($(#[$cfg:meta])* $pointer:ty;)+) => {$(
    $(#[$cfg])*
    impl<K, Q, C: Equivalentor<K, Q> + ?Sized> Equivalentor<K, Q> for $pointer {
      #[inline]
      fn equivalent(&self, key: K, query: Q) -> bool {
        C::equivalent(self, key, query)
      }
    }

    $(#[$cfg])*
    impl<K, Q, C: Comparator<K, Q> + ?Sized> Comparator<K, Q> for $pointer {
      #[inline]
      fn compare(&self, key: K, query: Q) -> Ordering {
        C::compare(self, key, query)
      }
    }

    $(#[$cfg])*
    impl<C: Order> Order for $pointer {
      const BYTES: Option<Direction> = C::BYTES;

      #[inline]
      fn name(&self) -> &str {
        C::name(self)
      }

      #[inline]
      fn summary(&self, key: &[u8]) -> u64 {
        C::summary(self, key)
      }

      #[inline]
      fn separator<'k>(&self, a: &'k [u8], b: &'k [u8]) -> &'k [u8] {
        C::separator(self, a, b)
      }
    }
  )+};
}

pointers! {
  &C;
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  std::boxed::Box<C>;
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  std::rc::Rc<C>;
  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  std::sync::Arc<C>;
}

#[cfg(test)]
mod tests;
