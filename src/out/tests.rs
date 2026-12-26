#[cfg(not(feature = "std"))]
extern crate std;

use core::{mem, mem::MaybeUninit};

use super::{FULL, Invalid, Out, fill};

type Done = Result<(), Invalid>;

/// Fills a buffer with room for eight bytes. Under Miri each byte that was not written is found when it
/// is read.
fn eight(write: impl FnOnce(Out<'_>) -> Done, check: impl FnOnce(Result<&mut [u8], Invalid>)) {
  check(fill(&mut [MaybeUninit::uninit(); 8], write));
}

#[test]
fn what_is_returned_was_written() {
  eight(|_| Ok(()), |all| assert_eq!(all.unwrap(), b""));
  eight(
    |mut out| {
      assert_eq!((out.room(), out.written().len()), (8, 0));
      out.put(b"ab")?;
      out.put(b"")?;
      assert_eq!(out.zeros(3)?, [0; 3]);
      out.zeros(1)?[0] = b'x';
      assert_eq!((out.room(), out.written().len()), (2, 6));
      Ok(())
    },
    |all| assert_eq!(all.unwrap(), b"ab\0\0\0x"),
  );
  eight(
    |mut out| {
      out.put(b"abcdefgh")?;
      assert!(out.zeros(0)?.is_empty());
      Ok(())
    },
    |all| assert_eq!(all.unwrap(), b"abcdefgh"),
  );
}

#[test]
fn a_part_sees_only_itself() {
  eight(
    |mut out| {
      out.put(b"ab")?;
      let mut part = out.part();
      assert_eq!(part.written(), b"");
      part.put(b"cd")?;
      part.written()[0] = b'x';
      let mut inner = part.part();
      inner.put(b"e")?;
      assert_eq!(inner.written(), b"e");
      assert_eq!(part.written(), b"xde");
      assert_eq!(out.written(), b"abxde");
      out.put(b"f")
    },
    |all| assert_eq!(all.unwrap(), b"abxdef"),
  );
}

#[test]
fn what_is_not_used_is_given_back() {
  eight(
    |mut out| {
      out.zeros(8)?[..3].copy_from_slice(b"abc");
      // It never makes it longer.
      out.truncate(5);
      out.truncate(7);
      out.truncate(usize::MAX);
      assert_eq!(out.written(), b"abc\0\0");
      out.truncate(3);
      out.put(b"d")
    },
    |all| assert_eq!(all.unwrap(), b"abcd"),
  );
}

/// Nobody has written the fourth byte.
#[test]
fn there_is_no_way_to_more_than_was_written() {
  eight(
    |mut out| {
      out.put(b"abc")?;
      out.truncate(4);
      Ok(())
    },
    |all| assert_eq!(all.unwrap(), b"abc"),
  );
}

#[test]
fn a_part_gives_back_only_its_own() {
  eight(
    |mut out| {
      out.put(b"ab")?;
      let mut part = out.part();
      part.put(b"cde")?;
      part.truncate(1);
      assert_eq!(part.written(), b"c");
      part.truncate(0);
      part.truncate(0);
      assert_eq!(out.written(), b"ab");
      Ok(())
    },
    |all| assert_eq!(all.unwrap(), b"ab"),
  );
}

#[test]
fn whoever_hides_that_there_was_no_room_is_found_out() {
  let full = |all: Result<&mut [u8], Invalid>| assert_eq!(all.unwrap_err(), FULL);
  eight(|mut out| out.put(b"123456789"), full);
  eight(|mut out| out.zeros(usize::MAX).map(|_| ()), full);
  eight(
    |mut out| {
      out.put(b"abc")?;
      assert_eq!(out.put(b"123456"), Err(FULL));
      // It has written nothing.
      assert_eq!(out.written(), b"abc");
      assert_eq!(out.room(), 5);
      Ok(())
    },
    full,
  );
  eight(
    |mut out| {
      let _ = out.part().zeros(9);
      out.truncate(0);
      out.put(b"fits")
    },
    full,
  );
}

#[test]
fn an_error_of_ones_own_comes_through() {
  #[derive(Debug, PartialEq)]
  enum Mine {
    Invalid(Invalid),
    Other,
  }

  impl From<Invalid> for Mine {
    fn from(invalid: Invalid) -> Self {
      Self::Invalid(invalid)
    }
  }

  let mut buffer = [MaybeUninit::uninit(); 2];
  assert_eq!(fill(&mut buffer, |_| Err(Mine::Other)), Err(Mine::Other));
  let too_long = fill::<Mine>(&mut buffer, |mut out| {
    out.put(b"abc")?;
    Ok(())
  });
  assert_eq!(too_long, Err(Mine::Invalid(FULL)));
  let swallowed = fill::<Mine>(&mut buffer, |mut out| {
    let _ = out.put(b"abc");
    Ok(())
  });
  assert_eq!(swallowed, Err(Mine::Invalid(FULL)));
}

/// An [`Out`] has its buffer and its count, and a swap takes both. So bytes land in the other buffer,
/// and each call still returns what is in its own.
#[test]
fn two_of_them_can_be_swapped() {
  let (mut one, mut two) = ([MaybeUninit::uninit(); 4], [MaybeUninit::uninit(); 4]);
  let outer = fill(&mut one, |mut a| {
    a.put(b"a")?;
    let inner = fill(&mut two, |b| {
      let (mut a, mut b) = (a, b);
      mem::swap(&mut a, &mut b);
      a.put(b"123")?;
      b.put(b"b")
    })?;
    assert_eq!(inner, b"123");
    Ok::<_, Invalid>(())
  });
  assert_eq!(outer.unwrap(), b"ab");
}

/// The buffer can be memory that has to stay initialised.
#[test]
fn what_is_behind_stays_as_it_was() {
  let mut buffer = [MaybeUninit::new(b'-'); 6];
  let len = fill(&mut buffer, |mut out| {
    out.zeros(4)?;
    out.truncate(1);
    out.put(b"b")
  });
  assert_eq!(len.unwrap().len(), 2);
  // SAFETY: All of them were initialised, and `fill` keeps them so.
  let all = buffer.map(|byte| unsafe { byte.assume_init() });
  assert_eq!(&all, b"\0b\0\0--");
}

#[test]
fn it_says_why() {
  let invalid = Invalid::new("no reason");
  assert_eq!(invalid.why(), "no reason");
  assert_eq!(std::format!("{invalid}"), "no reason");
}

#[cfg(feature = "std")]
#[test]
fn it_is_a_writer() {
  use std::io::{Error, ErrorKind, Write};

  let mut buffer = [MaybeUninit::uninit(); 8];
  // Not written as a literal in the call, so that it stays an argument of its own.
  let text = "ab";
  let written = fill(&mut buffer, |mut out| -> Result<(), Error> {
    write!(out, "{}-{}", 12, text)?;
    out.flush()
  });
  assert_eq!(written.unwrap(), b"12-ab");
  let error = fill(&mut buffer, |mut out| write!(out, "{:9}", 1)).unwrap_err();
  assert_eq!(error.kind(), ErrorKind::WriteZero);
  let error = fill(&mut buffer, |mut out| -> Result<(), Error> {
    let _ = write!(out, "{:9}", 1);
    Ok(())
  });
  assert_eq!(error.unwrap_err().kind(), ErrorKind::InvalidData);
}
