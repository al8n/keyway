use super::{Ascend, Descend, Order};

#[test]
fn separators_are_short() {
  let up = |a: &'static str, b: &'static str| Ascend.separator(a.as_bytes(), b.as_bytes());
  assert_eq!(up("user:0041", "user:0107"), b"user:01");
  assert_eq!(up("abc", "abcd"), b"abcd");
  assert_eq!(up("a", "b"), b"b");
  assert_eq!(up("", "abc"), b"a");
  let down = |a: &'static str, b: &'static str| Descend.separator(a.as_bytes(), b.as_bytes());
  assert_eq!(down("user:0107", "user:0041"), b"user:01");
  assert_eq!(down("user:01", "user:0041"), b"user:0041");
  assert_eq!(down("abcd", "abc"), b"abc");
  assert_eq!(down("abc", ""), b"a");
}

#[test]
fn a_summary_is_the_first_eight_bytes() {
  assert_eq!(Ascend.summary(b""), 0);
  assert_eq!(Ascend.summary(b"\x01"), 1 << 56);
  assert_eq!(Ascend.summary(b"\0\0\0\0\0\0\x01\x02"), 0x0102);
  assert_eq!(Ascend.summary(b"\0\0\0\0\0\0\x01\x02\x03"), 0x0102);
  assert_eq!(Descend.summary(b"\0\0\0\0\0\0\x01\x02\x03"), !0x0102);
}

/// The pointers hand on everything, and not only what has no default.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn a_pointer_is_what_it_points_to() {
  use std::{boxed::Box, rc::Rc, sync::Arc};

  use super::Direction;

  fn is_descend<O: Order>(order: O) {
    assert_eq!(O::BYTES, Some(Direction::Down));
    assert_eq!(order.name(), Descend.name());
    assert!(order.compare(b"a", b"b").is_gt() && !order.equivalent(b"a", b"b"));
    assert_eq!(order.summary(b"a"), Descend.summary(b"a"));
    assert_eq!(order.separator(b"abc", b"a"), b"ab");
  }
  // A variable, so that what is passed stays a reference: `Descend` itself is another case.
  let by_reference: &Descend = &Descend;
  is_descend(by_reference);
  is_descend(Box::new(Descend));
  is_descend(Rc::new(Descend));
  is_descend(Arc::new(&Descend));
}
