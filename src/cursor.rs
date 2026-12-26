//! How one goes along the entries of a store.

use core::{convert::Infallible, fmt};

use crate::{Entry, Key};

/// Why a [`Cursor`] did not get to where it was sent.
///
/// If neither can happen, both types are [`Infallible`]. Then a `Result<(), Stop<_, _>>` has no
/// size, and `let Ok(()) = cursor.next();` compiles. So there will never be a third reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop<N, E> {
  /// The cursor needs this first. Make the same call again when it is there.
  Need(N),
  /// It cannot be done.
  Error(E),
}

impl<N, E> Stop<N, E> {
  /// Says what is needed in another way, for a cursor that hands on what the one inside needs.
  #[inline]
  pub fn map_need<M>(self, f: impl FnOnce(N) -> M) -> Stop<M, E> {
    match self {
      Self::Need(need) => Stop::Need(f(need)),
      Self::Error(error) => Stop::Error(error),
    }
  }
}

impl<E> Stop<Infallible, E> {
  /// Returns the error: a cursor that never has to wait stops for nothing else.
  #[inline]
  pub fn into_error(self) -> E {
    match self {
      Self::Need(never) => match never {},
      Self::Error(error) => error,
    }
  }
}

impl Stop<Infallible, Infallible> {
  /// Returns whatever is asked for, because this is never called.
  ///
  /// So a cursor in memory can stand beside one that stops: `memory.next().map_err(Stop::never)`.
  #[inline]
  pub fn never<T>(self) -> T {
    match self.into_error() {}
  }
}

impl<N: fmt::Debug, E: fmt::Display> fmt::Display for Stop<N, E> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Need(need) => write!(f, "{need:?} has to be read first"),
      Self::Error(error) => error.fmt(f),
    }
  }
}

impl<N: fmt::Debug, E: core::error::Error> core::error::Error for Stop<N, E> {}

/// Goes along the entries of a store: all versions of all keys, in the order of
/// [`Key::compare`].
///
/// # Where it stands
///
/// On an entry, in front of the first, or behind the last. A new one stands in front of the first.
/// Every call has a meaning in every place: `next` in front of the first entry goes to the first,
/// `prev` behind the last goes to the last, and at the end of the way a cursor stays.
///
/// If it is made for a range, the store ends there for it. So a scan never waits for the block
/// behind its end.
///
/// **What it goes along does not change under way.** A cursor over a memtable that still grows is
/// made for one reader and leaves out what is newer. Otherwise an entry could appear between two
/// sources of a cursor over several, and send it forwards when it is asked to go back.
///
/// # When it has to wait
///
/// A cursor over something on a disk reads nothing by itself. It returns [`Stop::Need`], and who
/// asked reads what it needs, in whatever way, and **makes the same call again.** This is what the
/// cursor promises:
///
/// - `next` and `prev` that fail have not moved it. It still has its entry.
/// - `first`, `last` and the two seeks that fail leave it in front of the first entry, as new.
/// - A call that is made again at once, the same method with the same key and no other one that moves
///   the cursor in between, does not need again what the cursor was given for it, whether the call
///   before it stopped or succeeded. So a cursor keeps what its last call used until another one is
///   made.
///
/// And this is what the one who reads promises:
///
/// - What was read stays where the cursor looks for it until this cursor has been called again.
///
/// The third promise is what a cursor over several sources lives on. It sends all of them again until
/// all are there, also those that were there already. If one of these let go of what it has, it would
/// ask for it again, then the other one would, and so on for ever.
///
/// **Hold every cursor that can wait against [`check::waiting_cursor`](crate::check::waiting_cursor).**
/// To break one of these promises is easy, and nothing shows it until a cache is full.
///
/// [`Blocking`] waits, for a caller who is content with that. A cursor in memory has
/// `Need = Infallible`, and then nothing of all this is left. Everybody else writes a loop like this
/// one, with an `await` where it reads, or with another task that goes on in the meantime:
///
/// ```
/// use keyway::{Cursor, Stop};
///
/// fn count<C: Cursor>(cursor: &mut C, mut read: impl FnMut(C::Need)) -> Result<usize, C::Error> {
///   let mut count = 0;
///   loop {
///     match cursor.next() {
///       Ok(()) if cursor.entry().is_none() => return Ok(count),
///       Ok(()) => count += 1,
///       Err(Stop::Need(need)) => read(need),
///       Err(Stop::Error(error)) => return Err(error),
///     }
///   }
/// }
/// ```
///
/// A cursor that breaks its contract makes the one above it lose entries or repeat them, or ask for
/// ever.
///
/// # One entry for each step
///
/// Something that passes over entries, such as a reader that takes only the newest version of each
/// key, is no `Cursor`. In the middle of its way it has made some steps and waits for the next, so it
/// cannot say that it has not moved. It is a function that is called again.
pub trait Cursor {
  /// What the cursor can need first. It is up to the store what that looks like: the number of a
  /// block, a place that waits for one, or `()` if the store keeps a list of its own.
  type Need;
  /// What can go wrong.
  type Error;

  /// Goes to the first entry, or behind the last if there is none.
  fn first(&mut self) -> Result<(), Stop<Self::Need, Self::Error>>;

  /// Goes to the last entry, or in front of the first if there is none.
  fn last(&mut self) -> Result<(), Stop<Self::Need, Self::Error>>;

  /// Goes to the first entry that does not stand before `key`, or behind the last if there is none.
  fn seek_ge(&mut self, key: Key<'_>) -> Result<(), Stop<Self::Need, Self::Error>>;

  /// Goes to the last entry that stands before `key`, or in front of the first if there is none.
  fn seek_lt(&mut self, key: Key<'_>) -> Result<(), Stop<Self::Need, Self::Error>>;

  /// Goes to the next entry, or behind the last.
  fn next(&mut self) -> Result<(), Stop<Self::Need, Self::Error>>;

  /// Goes to the entry before, or in front of the first.
  fn prev(&mut self) -> Result<(), Stop<Self::Need, Self::Error>>;

  /// Returns the entry on which the cursor stands.
  fn entry(&self) -> Option<Entry<'_>>;
}

/// A pointer to a cursor is one, also if nobody knows which cursor it is:
/// `Box<dyn Cursor<Need = N, Error = E>>`.
macro_rules! pointers {
  ($($(#[$cfg:meta])* $pointer:ty;)+) => {$(
    $(#[$cfg])*
    impl<C: Cursor + ?Sized> Cursor for $pointer {
      type Need = C::Need;
      type Error = C::Error;

      #[inline]
      fn first(&mut self) -> Result<(), Stop<C::Need, C::Error>> {
        C::first(self)
      }

      #[inline]
      fn last(&mut self) -> Result<(), Stop<C::Need, C::Error>> {
        C::last(self)
      }

      #[inline]
      fn seek_ge(&mut self, key: Key<'_>) -> Result<(), Stop<C::Need, C::Error>> {
        C::seek_ge(self, key)
      }

      #[inline]
      fn seek_lt(&mut self, key: Key<'_>) -> Result<(), Stop<C::Need, C::Error>> {
        C::seek_lt(self, key)
      }

      #[inline]
      fn next(&mut self) -> Result<(), Stop<C::Need, C::Error>> {
        C::next(self)
      }

      #[inline]
      fn prev(&mut self) -> Result<(), Stop<C::Need, C::Error>> {
        C::prev(self)
      }

      #[inline]
      fn entry(&self) -> Option<Entry<'_>> {
        C::entry(self)
      }
    }
  )+};
}

pointers! {
  &mut C;
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  std::boxed::Box<C>;
}

/// A cursor that reads what the one inside needs, and asks it again.
///
/// `read` gets the need, and returns when it is satisfied: when the block is where the cursor looks
/// for it.
///
/// # Panics
/// In a build with debug assertions a call panics if the cursor needs something 10,000 times for it.
/// Then it would ask for ever: it does not keep what it was given, or `read` does not put it where the
/// cursor looks.
#[derive(Clone, Debug)]
pub struct Blocking<C, R> {
  cursor: C,
  read: R,
}

impl<C, R> Blocking<C, R> {
  /// Returns the cursor inside.
  #[inline]
  pub const fn get_ref(&self) -> &C {
    &self.cursor
  }

  /// Returns the cursor inside, to move it without waiting.
  #[inline]
  pub const fn get_mut(&mut self) -> &mut C {
    &mut self.cursor
  }

  /// Returns the cursor inside, where it stands.
  #[inline]
  pub fn into_inner(self) -> C {
    self.cursor
  }
}

impl<C, R> Blocking<C, R>
where
  C: Cursor,
  R: FnMut(C::Need) -> Result<(), C::Error>,
{
  /// Makes a cursor that waits.
  #[inline]
  pub const fn new(cursor: C, read: R) -> Self {
    Self { cursor, read }
  }

  /// Makes one call until the cursor is there.
  #[inline]
  fn until_done(
    &mut self,
    mut step: impl FnMut(&mut C) -> Result<(), Stop<C::Need, C::Error>>,
  ) -> Result<(), Stop<Infallible, C::Error>> {
    let mut needs = 0_u32;
    loop {
      match step(&mut self.cursor) {
        Ok(()) => return Ok(()),
        Err(Stop::Error(error)) => return Err(Stop::Error(error)),
        Err(Stop::Need(need)) => {
          needs = needs.wrapping_add(1);
          debug_assert!(needs < 10_000, "a cursor asks for ever");
          if let Err(error) = (self.read)(need) {
            return Err(Stop::Error(error));
          }
        }
      }
    }
  }
}

impl<C, R> Cursor for Blocking<C, R>
where
  C: Cursor,
  R: FnMut(C::Need) -> Result<(), C::Error>,
{
  type Need = Infallible;
  type Error = C::Error;

  fn first(&mut self) -> Result<(), Stop<Infallible, C::Error>> {
    self.until_done(C::first)
  }

  fn last(&mut self) -> Result<(), Stop<Infallible, C::Error>> {
    self.until_done(C::last)
  }

  fn seek_ge(&mut self, key: Key<'_>) -> Result<(), Stop<Infallible, C::Error>> {
    self.until_done(|cursor| cursor.seek_ge(key))
  }

  fn seek_lt(&mut self, key: Key<'_>) -> Result<(), Stop<Infallible, C::Error>> {
    self.until_done(|cursor| cursor.seek_lt(key))
  }

  fn next(&mut self) -> Result<(), Stop<Infallible, C::Error>> {
    self.until_done(C::next)
  }

  fn prev(&mut self) -> Result<(), Stop<Infallible, C::Error>> {
    self.until_done(C::prev)
  }

  #[inline]
  fn entry(&self) -> Option<Entry<'_>> {
    self.cursor.entry()
  }
}
