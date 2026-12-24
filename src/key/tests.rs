#[cfg(not(feature = "std"))]
extern crate std;

use core::cmp::Ordering;
use std::format;

use super::{Entry, Key, Kind, Stamp, Value};
use crate::{Ascend, Descend};

fn stamp(seq: u64, kind: Kind) -> Stamp {
  Stamp::new(seq, kind).unwrap()
}

#[test]
fn a_stamp_is_one_word() {
  assert_eq!(size_of::<Stamp>(), 8);
  let last = stamp(Stamp::MAX_SEQ, Kind::Pointer);
  assert_eq!(
    (last.seq(), last.kind()),
    (Stamp::MAX_SEQ, Some(Kind::Pointer))
  );
  assert_eq!(Stamp::new(Stamp::MAX_SEQ + 1, Kind::Set), None);
  assert_eq!(stamp(0x0123, Kind::Set).to_bits(), 0x0001_2301);
  assert_eq!(Stamp::from_bits(0x0001_2301), stamp(0x0123, Kind::Set));
}

/// The numbers stand in files.
#[test]
fn every_kind_has_its_number() {
  let kinds = [
    (0, Kind::Delete, Value::Delete),
    (1, Kind::Set, Value::Set(b"x")),
    (2, Kind::Pointer, Value::Pointer(b"x")),
    (3, Kind::DeleteRange, Value::DeleteRange(b"x")),
    (7, Kind::DeleteSized, Value::DeleteSized(b"x")),
  ];
  for (number, kind, value) in kinds {
    assert_eq!((Kind::from_u8(number), kind as u8), (Some(kind), number));
    let entry = Entry::new(Key::new(b"k", stamp(9, kind)), b"x");
    assert_eq!((entry.value(), value.kind()), (Some(value), kind));
    assert_eq!(value.bytes().is_empty(), number == 0);
    assert_eq!(kind.is_delete(), number == 0 || number == 7);
  }
  assert_eq!((0..=u8::MAX).filter_map(Kind::from_u8).count(), kinds.len());
  // A newer version of this crate has written it, or it is damaged.
  let unknown = Entry::new(Key::new(b"k", Stamp::from_bits(0x0177)), b"?");
  assert_eq!((unknown.value(), unknown.bytes()), (None, &b"?"[..]));
}

/// A reader at 5 finds the entries with this number and the older ones behind its place, and the newer
/// ones in front of it.
#[test]
fn a_snapshot_is_a_place() {
  let at_5 = Stamp::as_of(5);
  for number in 0..=u8::MAX {
    let bits = |seq: u64| Stamp::from_bits((seq << 8) | u64::from(number));
    assert!(bits(5) <= at_5 && bits(6) > at_5 && bits(4) < at_5);
  }
  assert_eq!(at_5.kind(), None);
  assert_eq!(Stamp::as_of(Stamp::MAX_SEQ), Stamp::NEWEST);
  assert_eq!(Stamp::as_of(u64::MAX), Stamp::NEWEST);
  assert_eq!(Stamp::OLDEST, stamp(0, Kind::Delete));
}

#[test]
fn the_newest_entry_of_a_key_stands_first() {
  let [old, new] = [1, 2].map(|seq| stamp(seq, Kind::Set));
  let a = |stamp| Key::new(b"a", stamp);
  let b = |stamp| Key::new(b"b", stamp);
  assert_eq!(a(new).compare(&a(old), &Ascend), Ordering::Less);
  assert_eq!(a(old).compare(&b(new), &Ascend), Ordering::Less);
  assert_eq!(a(old).compare(&a(old), &Ascend), Ordering::Equal);
  // The order says which key stands first, and nothing about the versions of one.
  assert_eq!(a(new).compare(&a(old), &Descend), Ordering::Less);
  assert_eq!(a(old).compare(&b(new), &Descend), Ordering::Greater);
  assert_eq!(
    Key::as_of(b"a", 1).compare(&a(old), &Ascend),
    Ordering::Less
  );
  assert_eq!(
    Key::as_of(b"a", 1).compare(&a(new), &Ascend),
    Ordering::Greater
  );
}

#[test]
fn a_stamp_shows_both_of_its_parts() {
  assert_eq!(format!("{:?}", stamp(7, Kind::Set)), "7/Set");
  assert_eq!(format!("{:?}", Stamp::from_bits(0x0177)), "1/0x77");
}
