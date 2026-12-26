#[cfg(not(feature = "std"))]
extern crate std;

use core::{cell::Cell, cmp::Ordering};
use std::{vec, vec::Vec};

use super::{comparator, order, ordered, query, stored, waiting_rounds};
use crate::{
  Ascend, Comparator, Descend, Direction, Equivalentor, Invalid, Natural, Order, Out, Stored,
};

fn strange_keys() -> Vec<Vec<u8>> {
  // Under Miri each comparison takes long, and there is one for every three keys.
  let letters: &[&[u8]] = if cfg!(miri) {
    &[b"", b"\0", b"\xff"]
  } else {
    &[b"", b"\0", b"a", b"b", b"\xff"]
  };
  let mut keys = vec![
    b"common prefix 1".to_vec(),
    b"common prefix 12".to_vec(),
    b"common 9".to_vec(),
  ];
  for a in letters {
    for b in letters {
      keys.push([*a, *b].concat());
      if !cfg!(miri) {
        keys.extend(letters.iter().map(|c| [*a, *b, *c].concat()));
      }
    }
  }
  keys.sort();
  keys.dedup();
  keys
}

fn holds<O: Order>(which: &O) -> Result<(), &'static str> {
  let keys = strange_keys();
  let keys: Vec<&[u8]> = keys.iter().map(Vec::as_slice).collect();
  order(which, &keys)
}

#[test]
fn the_orders_of_the_crate_are_orders() {
  assert_eq!(holds(&Ascend), Ok(()));
  assert_eq!(holds(&Descend), Ok(()));
  assert_eq!(holds(&&Descend), Ok(()));
  let pairs = [(2, "a"), (1, "b"), (1, ""), (3, "a")];
  assert_eq!(comparator(&Natural, &pairs), Ok(()));
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn a_comparator_can_be_chosen_while_the_program_runs() {
  use std::sync::Arc;

  type Chosen = Arc<dyn for<'a> Comparator<&'a [u8]> + Send + Sync>;

  let keys: [&[u8]; 3] = [b"a", b"ab", b""];
  let [up, down]: [Chosen; 2] = [Arc::new(Ascend), Arc::new(Descend)];
  for (chosen, side) in [(&up, Ordering::Less), (&down, Ordering::Greater)] {
    assert_eq!(comparator(chosen, &keys), Ok(()));
    assert_eq!(chosen.compare(keys[0], keys[1]), side);
    assert!(!chosen.equivalent(keys[0], keys[1]));
  }
}

/// Pairs of numbers. The first one says which key it is, but for the things that `WHAT` names.
struct Pairs<const WHAT: u8>;

impl<const WHAT: u8> Equivalentor<(u8, u8)> for Pairs<WHAT> {
  fn equivalent(&self, a: (u8, u8), b: (u8, u8)) -> bool {
    match WHAT {
      // Not even to itself.
      1 => false,
      // The second one does not stand side by side.
      2 => a.1 == b.1,
      3 => a.0 <= b.0,
      // Neighbours, and theirs are not.
      4 => a.0.abs_diff(b.0) <= 1,
      _ => a.0 == b.0,
    }
  }
}

impl<const WHAT: u8> Comparator<(u8, u8)> for Pairs<WHAT> {
  fn compare(&self, a: (u8, u8), b: (u8, u8)) -> Ordering {
    match WHAT {
      5 => Ordering::Less,
      // A stone, a paper, and scissors.
      6 if a.0 != b.0 && (a.0 + 1) % 3 == b.0 => Ordering::Less,
      6 if a.0 != b.0 => Ordering::Greater,
      _ => a.cmp(&b),
    }
  }
}

impl<const WHAT: u8> Equivalentor<(u8, u8), u8> for Pairs<WHAT> {
  fn equivalent(&self, key: (u8, u8), first: u8) -> bool {
    match WHAT {
      7 => key.1 == first,
      // Those with the same first one, and others that do not stand beside them.
      9 => key.0 == first || key.0 == first + 2,
      _ => key.0 == first,
    }
  }
}

impl<const WHAT: u8> Comparator<(u8, u8), u8> for Pairs<WHAT> {
  fn compare(&self, key: (u8, u8), first: u8) -> Ordering {
    if WHAT == 8 {
      first.cmp(&key.0)
    } else {
      key.0.cmp(&first)
    }
  }
}

#[test]
fn an_equality_can_be_coarser_than_the_order() {
  let keys = [(1, 1), (0, 1), (2, 0), (1, 0), (0, 0), (2, 1), (1, 1)];
  assert_eq!(comparator(&Pairs::<0>, &keys), Ok(()));
  assert_eq!(query(&Pairs::<0>, &keys, &[0_u8, 1, 2, 3]), Ok(()));

  let wrong = [
    comparator(&Pairs::<1>, &keys),
    comparator(&Pairs::<2>, &keys),
    comparator(&Pairs::<3>, &keys),
    comparator(&Pairs::<4>, &keys),
    comparator(&Pairs::<5>, &keys),
    comparator(&Pairs::<6>, &keys),
    query(&Pairs::<7>, &keys, &[0_u8, 1]),
    query(&Pairs::<8>, &keys, &[0_u8, 1]),
    query(&Pairs::<9>, &keys, &[0_u8, 1]),
  ];
  let found = [
    "two keys are equal and not equivalent",
    "keys that are equivalent do not stand side by side",
    "a key is equivalent to one that is not equivalent to it",
    "keys that are equivalent do not stand side by side",
    "two keys stand on the same side of each other",
    "three keys go round in a circle",
    "a key is equal to a query and not equivalent to it",
    "a key in front of another stands behind it for a query",
    "what a query looks for does not stand side by side",
  ];
  assert_eq!(wrong.map(Result::unwrap_err), found);
}

/// Does not tell apart the case of letters. That makes a comparator, but no order.
struct NoCase;

impl Equivalentor<&[u8]> for NoCase {
  fn equivalent(&self, a: &[u8], b: &[u8]) -> bool {
    a.eq_ignore_ascii_case(b)
  }
}

impl Comparator<&[u8]> for NoCase {
  fn compare(&self, a: &[u8], b: &[u8]) -> Ordering {
    let lower = |byte: &u8| byte.to_ascii_lowercase();
    a.iter().map(lower).cmp(b.iter().map(lower))
  }
}

impl Order for NoCase {
  fn name(&self) -> &str {
    "no case"
  }
}

/// The order of the bytes, and something that is wrong beside it.
struct Wrong<const WHAT: u8>;

impl<const WHAT: u8> Equivalentor<&[u8]> for Wrong<WHAT> {
  fn equivalent(&self, a: &[u8], b: &[u8]) -> bool {
    a == b
  }
}

impl<const WHAT: u8> Comparator<&[u8]> for Wrong<WHAT> {
  fn compare(&self, a: &[u8], b: &[u8]) -> Ordering {
    if WHAT == 4 { b.cmp(a) } else { a.cmp(b) }
  }
}

impl<const WHAT: u8> Order for Wrong<WHAT> {
  const BYTES: Option<Direction> = match WHAT {
    0 => Some(Direction::Down),
    4 => Some(Direction::Up),
    _ => None,
  };

  fn name(&self) -> &str {
    if WHAT == 1 { "" } else { "wrong" }
  }

  fn summary(&self, key: &[u8]) -> u64 {
    if WHAT == 2 { !(key.len() as u64) } else { 0 }
  }

  fn separator<'k>(&self, a: &'k [u8], b: &'k [u8]) -> &'k [u8] {
    if WHAT == 3 { a } else { b }
  }
}

#[test]
fn wrong_orders_are_found() {
  let keys: [&[u8]; 3] = [b"AB", b"ab", b"b"];
  assert_eq!(comparator(&NoCase, &keys), Ok(()));
  let found = [
    order(&NoCase, &keys),
    holds(&Wrong::<0>),
    holds(&Wrong::<1>),
    holds(&Wrong::<2>),
    holds(&Wrong::<3>),
    holds(&Wrong::<4>),
  ];
  let wrong = [
    "two keys are the same, and their bytes are not",
    "it is not the order of the bytes, turned round",
    "its name has not 1 to 255 bytes",
    "the summary contradicts the order",
    "the separator does not part the keys",
    "it is not the order of the bytes",
  ];
  assert_eq!(found.map(Result::unwrap_err), wrong);
  // Without a direction every step of it is right, only slower.
  assert_eq!(holds(&Wrong::<5>), Ok(()));
}

/// Numbers of one byte. `WHAT` breaks one rule.
struct Liar<const WHAT: u8>;

#[allow(unsafe_code)]
impl<const WHAT: u8> Stored for Liar<WHAT> {
  type View<'a> = u8;
  const ORDERED: bool = true;

  fn size(_: &u8) -> usize {
    match WHAT {
      0 => 0,
      11 => 2048,
      12 | 13 => 1025,
      14 => usize::MAX,
      15..=17 => 1024,
      _ => 1,
    }
  }

  fn encode(view: &u8, mut out: Out<'_>) -> Result<(), Invalid> {
    match WHAT {
      6 => return Err(Invalid::new("never")),
      10 => {
        out.zeros(2)?[0] = *view;
        out.truncate(1);
        return Ok(());
      }
      12 => {
        out.zeros(1025)?[0] = *view;
        out.truncate(1);
        return Ok(());
      }
      13 => {
        out.zeros(1026)?[0] = *view;
        out.truncate(1);
        return Ok(());
      }
      15 => {
        let room = out.room();
        out.zeros(room)?[0] = *view;
        return Ok(());
      }
      16 => {
        out.zeros(1025)?[0] = *view;
        out.truncate(1024);
        return Ok(());
      }
      17 => {
        let byte = if out.room() == 1024 { !*view } else { *view };
        return out.put(&[byte]);
      }
      _ => {}
    }
    let byte = match WHAT {
      7 => !*view,
      8 | 9 => *view & 0x7f,
      _ => *view,
    };
    // It hides that there was no room.
    let _ = out.put(&[byte]);
    Ok(())
  }

  fn decode(bytes: &[u8]) -> Result<u8, Invalid> {
    match WHAT {
      1 => Err(Invalid::new("never")),
      2 => Ok(bytes[0].wrapping_add(1)),
      7 => Ok(!bytes[0]),
      9 => Ok(bytes[0] | 0x80),
      _ => Ok(bytes[0]),
    }
  }

  fn as_bytes(_: &u8) -> Option<&[u8]> {
    if WHAT == 3 { Some(b"x") } else { None }
  }

  unsafe fn decode_unchecked(bytes: &[u8]) -> u8 {
    match WHAT {
      5 => 0,
      7 => !bytes[0],
      _ => bytes[0],
    }
  }
}

/// Writes how often it has been written.
struct Counts;

impl Stored for Counts {
  type View<'a> = &'a Cell<u8>;

  fn size(_: &&Cell<u8>) -> usize {
    1
  }

  fn encode(view: &&Cell<u8>, mut out: Out<'_>) -> Result<(), Invalid> {
    view.set(view.get() + 1);
    out.put(&[view.get()])
  }

  fn decode(_: &[u8]) -> Result<&Cell<u8>, Invalid> {
    Err(Invalid::new("never"))
  }
}

#[test]
fn wrong_types_are_found() {
  let found = [
    stored::<Liar<0>>(&[7], |a, b| a == b),
    stored::<Liar<1>>(&[7], |a, b| a == b),
    stored::<Liar<2>>(&[7], |a, b| a == b),
    stored::<Liar<3>>(&[7], |a, b| a == b),
    stored::<Liar<5>>(&[7], |a, b| a == b),
    stored::<Liar<6>>(&[7], |a, b| a == b),
    stored::<Liar<8>>(&[128, 129], |a, b| a == b),
    stored::<Liar<9>>(&[128, 129], |a, b| a == b),
    stored::<Liar<10>>(&[7], |a, b| a == b),
    stored::<Counts>(&[&Cell::new(0)], |a, b| a.get() == b.get()),
    ordered::<Liar<0>>(&[7], |a, b| a == b),
    ordered::<Liar<7>>(&[7, 8], |a, b| a == b),
    ordered::<Liar<8>>(&[128, 129], |a, b| a == b),
    ordered::<Liar<9>>(&[128, 129], |a, b| a == b),
  ];
  let wrong = [
    "a view has more bytes than its size",
    "`decode` refuses what `encode` has written",
    "`decode` gives another view than `encode` got",
    "`as_bytes` is not what `encode` writes",
    "`decode_unchecked` gives another view than `decode`",
    "a view cannot be written, or not behind something else",
    "`decode` gives another view than `encode` got",
    "`decode_unchecked` gives another view than `decode`",
    "`encode` needs more room than `size` says",
    "`encode` writes something else each time",
    "a view cannot be written",
    "the bytes stand in another order than the views",
    "`decode` gives another view than `encode` got",
    "`decode_unchecked` gives another view than `decode`",
  ];
  assert_eq!(found.map(Result::unwrap_err), wrong);
  // Byte comparisons stay in place beside the view predicate.
  assert_eq!(
    stored::<Liar<2>>(&[7], |_, _| true),
    Err("`decode` gives another view than `encode` got")
  );
  assert_eq!(
    stored::<Liar<5>>(&[7], |_, _| true),
    Err("`decode_unchecked` gives another view than `decode`")
  );
  assert_eq!(
    ordered::<Liar<2>>(&[7], |_, _| true),
    Err("`decode` gives another view than `encode` got")
  );
  assert_eq!(
    ordered::<Liar<5>>(&[7], |_, _| true),
    Err("`decode_unchecked` gives another view than `decode`")
  );
  assert_eq!(stored::<Liar<4>>(&[7], u8::eq), Ok(()));
  assert_eq!(ordered::<Liar<4>>(&[7, 8, 7], u8::eq), Ok(()));
  // It has another order, and says nothing against it.
  assert_eq!(stored::<Liar<7>>(&[7, 8], |a, b| a == b), Ok(()));
  // A declared size above the checker's maximum is an upper bound and does not panic.
  assert_eq!(stored::<Liar<11>>(&[7], |a, b| a == b), Ok(()));
}

#[test]
fn a_view_of_1024_bytes_fits_behind_the_prefix() {
  assert_eq!(stored::<[u8; 1024]>(&[&[0; 1024]], |a, b| a == b), Ok(()));
  assert_eq!(
    stored::<Liar<15>>(&[7], |a, b| a == b),
    Err("a view has more bytes than its size")
  );
  assert_eq!(
    stored::<Liar<16>>(&[7], |a, b| a == b),
    Err("`encode` needs more room than `size` says")
  );
  assert_eq!(
    stored::<Liar<17>>(&[7], |a, b| a == b),
    Err("`encode` writes something else each time")
  );
}

#[test]
fn views_declaring_more_than_1024_bytes_are_checked_as_the_build_allows() {
  if cfg!(any(feature = "std", feature = "alloc")) {
    assert_eq!(stored::<Liar<12>>(&[7], |a, b| a == b), Ok(()));
    assert_eq!(
      stored::<Liar<13>>(&[7], |a, b| a == b),
      Err("`encode` needs more room than `size` says")
    );
    assert_eq!(
      stored::<Liar<14>>(&[7], |a, b| a == b),
      Err("a view needs more room than memory has")
    );
  } else {
    assert_eq!(
      stored::<Liar<12>>(&[7], |a, b| a == b),
      Err("a view needs more room than this build has")
    );
    assert_eq!(
      stored::<Liar<13>>(&[7], |a, b| a == b),
      Err("a view needs more room than this build has")
    );
    assert_eq!(stored::<Liar<14>>(&[7], |a, b| a == b), Ok(()));
  }
}

/// A type whose decoded view uses another internal representation (`decoded == true`) than the
/// caller's view (`decoded == false`), while representing the same logical byte.
struct Split<const WHAT: u8>;

#[allow(unsafe_code)]
impl<const WHAT: u8> Stored for Split<WHAT> {
  type View<'a> = (u8, bool);

  fn size(&(_, decoded): &(u8, bool)) -> usize {
    if !decoded {
      return 1;
    }
    match WHAT {
      0 => 0,
      3 => 2048,
      _ => 1,
    }
  }

  fn encode(&(byte, decoded): &(u8, bool), mut out: Out<'_>) -> Result<(), Invalid> {
    if decoded {
      match WHAT {
        1 | 4 => {
          out.zeros(2)?[0] = byte;
          out.truncate(1);
          return Ok(());
        }
        3 => {
          out.zeros(2048)?[0] = byte;
          out.truncate(1);
          return Ok(());
        }
        _ => {}
      }
    }
    out.put(&[byte])
  }

  fn decode(bytes: &[u8]) -> Result<(u8, bool), Invalid> {
    Ok((bytes[0], WHAT != 4))
  }

  fn as_bytes(&(_, decoded): &(u8, bool)) -> Option<&[u8]> {
    if decoded && WHAT == 2 {
      Some(b"x")
    } else {
      None
    }
  }

  unsafe fn decode_unchecked(bytes: &[u8]) -> (u8, bool) {
    (bytes[0], true)
  }
}

#[test]
fn decoded_views_are_checked_with_their_own_size_and_bytes() {
  assert_eq!(
    stored::<Split<0>>(&[(7, false)], |a, b| a.0 == b.0),
    Err("a view has more bytes than its size")
  );
  assert_eq!(
    stored::<Split<1>>(&[(7, false)], |a, b| a.0 == b.0),
    Err("`encode` needs more room than `size` says")
  );
  assert_eq!(
    stored::<Split<2>>(&[(7, false)], |a, b| a.0 == b.0),
    Err("`as_bytes` is not what `encode` writes")
  );
  if cfg!(any(feature = "std", feature = "alloc")) {
    assert_eq!(stored::<Split<3>>(&[(7, false)], |a, b| a.0 == b.0), Ok(()));
  } else {
    assert_eq!(
      stored::<Split<3>>(&[(7, false)], |a, b| a.0 == b.0),
      Err("a view needs more room than this build has")
    );
  }
  assert_eq!(
    stored::<Split<4>>(&[(7, false)], |a, b| a.0 == b.0),
    Err("`encode` needs more room than `size` says")
  );
}

#[test]
fn waiting_cursor_rounds_do_not_overflow() {
  assert_eq!(waiting_rounds(0), Ok((1, 50)));
  let last = usize::MAX / 50 - 1;
  assert_eq!(waiting_rounds(last), Ok((last + 1, (last + 1) * 50)));
  assert_eq!(waiting_rounds(last + 1), Err("too many entries"));
  assert_eq!(waiting_rounds(usize::MAX), Err("too many entries"));
}
