//! Where bytes are written that are not initialised yet.

use core::{fmt, mem::MaybeUninit};

/// What a type answers for a view that it cannot write, and for bytes that are not its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid(&'static str);

impl Invalid {
  /// `why` ends the sentence "This is no valid value: ...".
  #[inline]
  pub const fn new(why: &'static str) -> Self {
    Self(why)
  }

  /// Returns the words that it was made with.
  #[inline]
  pub const fn why(&self) -> &'static str {
    self.0
  }
}

impl fmt::Display for Invalid {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.0)
  }
}

impl core::error::Error for Invalid {}

#[cfg(feature = "std")]
#[cfg_attr(docsrs, doc(cfg(feature = "std")))]
impl From<Invalid> for std::io::Error {
  fn from(invalid: Invalid) -> Self {
    Self::new(std::io::ErrorKind::InvalidData, invalid)
  }
}

/// Lets `write` fill `buffer` from its start, and returns the bytes that it has written.
///
/// **They are initialised, whatever `write` does.** An [`Out`] counts what goes through it, and
/// `write` can neither change the count nor make another `Out` for this memory, nor keep the one that
/// it gets. So this is how a store takes bytes from code that it does not know:
///
/// ```
/// use keyway::{Invalid, fill};
///
/// let mut value = Vec::<u8>::with_capacity(16);
/// let len = fill(value.spare_capacity_mut(), |mut out| out.put(b"abc"))?.len();
/// // SAFETY: `fill` returned them.
/// unsafe { value.set_len(len) };
/// assert_eq!(value, b"abc");
/// # Ok::<_, Invalid>(())
/// ```
///
/// It never puts a byte into the buffer that is not initialised, so the buffer can also be part of
/// memory that is initialised and has to stay so.
///
/// # Errors
/// If `write` fails, and if it had more to write than there was room for, whether it says so or not.
#[inline]
pub fn fill<E: From<Invalid>>(
  buffer: &mut [MaybeUninit<u8>],
  write: impl FnOnce(Out<'_>) -> Result<(), E>,
) -> Result<&mut [u8], E> {
  let mut state = State {
    len: 0,
    full: false,
  };
  write(Out {
    buffer: &mut *buffer,
    state: &mut state,
    start: 0,
  })?;
  if state.full {
    return Err(FULL.into());
  }
  // SAFETY: The first `len` bytes are initialised: see `State::len`.
  Ok(unsafe { buffer[..state.len].assume_init_mut() })
}

pub(crate) const FULL: Invalid = Invalid::new("it is longer than the size that was given for it");

/// What one call of [`fill`] knows. It lives in the frame of that call.
#[derive(Debug)]
struct State {
  /// How many bytes of the buffer are written.
  ///
  /// **So many bytes at its start are initialised, always.** An [`Out`] has the buffer and the state of
  /// the same call: only `fill` and [`Out::part`] make one, and its fields are private. The number
  /// grows in [`Out::put`] and [`Out::zeros`] alone, by the bytes that were just written behind it, and
  /// a byte that was written stays initialised.
  len: usize,
  /// Whether there was no room for some.
  full: bool,
}

/// Where the bytes of a key or of a value go, one piece behind the other.
///
/// Only [`fill`] makes one, for the time of one call, and it is passed on by value. What writes a part
/// of a value gets a [`part`](Self::part), and sees nothing of what stands before it.
///
/// It cannot be kept:
///
/// ```compile_fail,E0521
/// use core::mem::MaybeUninit;
/// use keyway::{Invalid, fill};
///
/// let mut kept = None;
/// let mut buffer = [MaybeUninit::uninit(); 4];
/// let _ = fill(&mut buffer, |out| {
///   kept = Some(out);
///   Ok::<_, Invalid>(())
/// });
/// ```
#[derive(Debug)]
pub struct Out<'a> {
  buffer: &'a mut [MaybeUninit<u8>],
  state: &'a mut State,
  /// Where this part begins, never behind `state.len`.
  start: usize,
}

impl Out<'_> {
  /// Writes `bytes` behind what is there.
  ///
  /// # Errors
  /// If there is no room for all of them. Then it writes none, and [`fill`] fails in any case.
  #[inline]
  pub fn put(&mut self, bytes: &[u8]) -> Result<(), Invalid> {
    self.next(bytes.len())?.write_copy_of_slice(bytes);
    self.state.len += bytes.len();
    Ok(())
  }

  /// Writes `len` zeros and returns them, for something that fills a `&mut [u8]`.
  ///
  /// If it does not use all of them, [`truncate`](Self::truncate) gives the rest back:
  ///
  /// ```
  /// use core::mem::MaybeUninit;
  /// use keyway::{Invalid, fill};
  ///
  /// /// Fills a part of `to`, as something that compresses does, and says how much.
  /// fn compress(to: &mut [u8]) -> usize {
  ///   to[..3].copy_from_slice(b"abc");
  ///   3
  /// }
  ///
  /// let mut buffer = [MaybeUninit::uninit(); 100];
  /// let value = fill(&mut buffer, |mut out| {
  ///   let room = out.room();
  ///   let len = compress(out.zeros(room)?);
  ///   out.truncate(len);
  ///   Ok::<_, Invalid>(())
  /// })?;
  /// assert_eq!(value, b"abc");
  /// # Ok::<_, Invalid>(())
  /// ```
  ///
  /// # Errors
  /// As [`put`](Self::put).
  #[inline]
  pub fn zeros(&mut self, len: usize) -> Result<&mut [u8], Invalid> {
    let from = self.state.len;
    self.next(len)?.fill(MaybeUninit::new(0));
    self.state.len += len;
    // SAFETY: As in `fill`.
    Ok(unsafe { self.buffer[from..self.state.len].assume_init_mut() })
  }

  /// Returns what this one has written so far, to change it: a length or a checksum that stands in
  /// front of what it is about.
  #[inline]
  pub fn written(&mut self) -> &mut [u8] {
    // SAFETY: As in `fill`.
    unsafe { self.buffer[self.start..self.state.len].assume_init_mut() }
  }

  /// Keeps the first `len` bytes of what this one has written, and gives the others back. If there are
  /// not so many, nothing happens.
  ///
  /// If there was no room for something, that is not forgotten.
  #[inline]
  pub fn truncate(&mut self, len: usize) {
    self.state.len = self.state.len.min(self.start.saturating_add(len));
  }

  /// Returns how many bytes there is still room for.
  #[inline]
  pub fn room(&self) -> usize {
    self.buffer.len() - self.state.len
  }

  /// Returns the place behind what is there, for something that writes a part.
  ///
  /// It sees and changes only what it has written itself. The one who gave it sees all of it afterwards:
  ///
  /// ```
  /// use core::mem::MaybeUninit;
  /// use keyway::{Invalid, Out, fill};
  ///
  /// /// Writes how long the text is, and the text.
  /// fn write(text: &str, mut out: Out<'_>) -> Result<(), Invalid> {
  ///   out.zeros(1)?;
  ///   out.put(text.as_bytes())?;
  ///   out.written()[0] = text.len() as u8;
  ///   Ok(())
  /// }
  ///
  /// let mut buffer = [MaybeUninit::uninit(); 16];
  /// let both = fill(&mut buffer, |mut out| {
  ///   write("ab", out.part())?;
  ///   write("c", out.part())
  /// })?;
  /// assert_eq!(both, b"\x02ab\x01c");
  /// # Ok::<_, Invalid>(())
  /// ```
  #[inline]
  pub fn part(&mut self) -> Out<'_> {
    Out {
      start: self.state.len,
      buffer: &mut *self.buffer,
      state: &mut *self.state,
    }
  }

  /// Returns the next `len` bytes, which are not written yet.
  #[inline]
  fn next(&mut self, len: usize) -> Result<&mut [MaybeUninit<u8>], Invalid> {
    match self.buffer[self.state.len..].get_mut(..len) {
      Some(next) => Ok(next),
      None => {
        self.state.full = true;
        Err(FULL)
      }
    }
  }
}

#[cfg(feature = "std")]
#[cfg_attr(docsrs, doc(cfg(feature = "std")))]
impl std::io::Write for Out<'_> {
  /// Writes all of `bytes` or fails.
  #[inline]
  fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
    match self.put(bytes) {
      Ok(()) => Ok(bytes.len()),
      Err(full) => Err(std::io::Error::new(std::io::ErrorKind::WriteZero, full)),
    }
  }

  #[inline]
  fn flush(&mut self) -> std::io::Result<()> {
    Ok(())
  }
}

#[cfg(test)]
mod tests;
