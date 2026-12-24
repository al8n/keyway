#[cfg(not(feature = "std"))]
extern crate std;

use core::fmt::Debug;
use std::vec::Vec;

use super::{Stored, TOO_LONG, with_bytes};
use crate::{
  Invalid, Out,
  check::{ordered, stored},
};

/// Holds the types against the bytes that files have. They are the same on every processor.
#[track_caller]
fn is<'a, K>(view: K::View<'a>, bytes: &'a [u8])
where
  K: Stored + ?Sized,
  K::View<'a>: Debug + PartialEq,
{
  let written: Vec<u8> = with_bytes::<K, _>(&view, <[u8]>::to_vec).unwrap();
  assert_eq!(written, bytes);
  assert_eq!(K::size(&view), bytes.len());
  assert_eq!(K::decode(bytes), Ok(view));
}

#[test]
fn every_type_has_its_bytes() {
  is::<[u8]>(b"\xff\0", b"\xff\0");
  is::<[u8; 2]>(b"\xff\0", b"\xff\0");
  is::<str>("é", b"\xc3\xa9");
  is::<()>((), b"");
  is::<u8>(0x01, b"\x01");
  is::<u16>(0x0102, b"\x01\x02");
  is::<u32>(0x0102_0304, b"\x01\x02\x03\x04");
  is::<u64>(0x0102, b"\0\0\0\0\0\0\x01\x02");
  is::<u128>(0x0102, b"\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x01\x02");
  is::<i8>(-1, b"\x7f");
  is::<i16>(-2, b"\x7f\xfe");
  is::<i32>(1, b"\x80\0\0\x01");
  is::<i64>(i64::MIN, b"\0\0\0\0\0\0\0\0");
  is::<i128>(
    -1,
    b"\x7f\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff",
  );
  is::<f32>(1.0, b"\xbf\x80\0\0");
  is::<f32>(-1.0, b"\x40\x7f\xff\xff");
  is::<f64>(0.0, b"\x80\0\0\0\0\0\0\0");
  is::<f64>(-0.0, b"\x7f\xff\xff\xff\xff\xff\xff\xff");
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn the_names_of_owned_types_are_other_names() {
  is::<std::string::String>("é", b"\xc3\xa9");
  is::<Vec<u8>>(b"\xff\0", b"\xff\0");
  assert_eq!(ordered::<std::string::String>(&["b", "a"]), Ok(()));
  assert_eq!(stored::<Vec<u8>>(&[b"ab", b""]), Ok(()));
  assert!(std::string::String::decode(b"\xff").is_err());
  // SAFETY: `decode` takes these bytes.
  assert_eq!(unsafe { std::string::String::decode_unchecked(b"a") }, "a");
}

macro_rules! numbers {
  ($($number:ident),+) => {$({
    let numbers = [$number::MIN, $number::MIN + 1, 0, 1, 2, 63, 64, $number::MAX - 1, $number::MAX];
    assert_eq!(stored::<$number>(&numbers), Ok(()));
    assert_eq!(ordered::<$number>(&numbers), Ok(()));
  })+};
}

#[test]
fn the_bytes_stand_in_the_order_of_the_views() {
  numbers!(u8, u16, u32, u64, u128, i8, i16, i32, i64, i128);
  assert_eq!(ordered::<i64>(&[-1, -2, -256, 255, 256]), Ok(()));
  let words = ["", "a", "a\0", "ab", "b", "é", "漢", "😀"];
  assert_eq!(stored::<str>(&words), Ok(()));
  assert_eq!(ordered::<str>(&words), Ok(()));
  assert_eq!(ordered::<[u8; 2]>(&[b"ab", b"aa", b"b\0"]), Ok(()));
  assert_eq!(stored::<[u8; 2]>(&[b"ab"]), Ok(()));
  assert_eq!(stored::<()>(&[()]), Ok(()));
}

#[test]
fn floats_stand_in_their_total_order() {
  let mut numbers = [
    0.0,
    -0.0,
    1.5,
    -1.5,
    f64::MIN,
    f64::MAX,
    f64::INFINITY,
    -f64::INFINITY,
    f64::NAN,
    -f64::NAN,
    f64::from_bits(1),
  ];
  assert_eq!(stored::<f64>(&numbers), Ok(()));
  numbers.sort_by(f64::total_cmp);
  let bytes = numbers.map(|number| with_bytes::<f64, _>(&number, <[u8]>::to_vec).unwrap());
  assert!(bytes.is_sorted_by(|a, b| a < b));

  let mut numbers = [
    0.0,
    -0.0,
    0.5,
    -0.5,
    f32::MIN,
    f32::MAX,
    f32::NAN,
    -f32::NAN,
  ];
  assert_eq!(stored::<f32>(&numbers), Ok(()));
  numbers.sort_by(f32::total_cmp);
  let bytes = numbers.map(|number| with_bytes::<f32, _>(&number, <[u8]>::to_vec).unwrap());
  assert!(bytes.is_sorted_by(|a, b| a < b));
}

#[test]
fn foreign_bytes_are_refused() {
  assert!(u32::decode(b"abc").is_err() && u32::decode(b"abcde").is_err());
  assert!(f64::decode(b"").is_err() && i8::decode(b"").is_err());
  assert!(<()>::decode(b"a").is_err());
  assert!(<[u8; 3]>::decode(b"ab").is_err());
  // A byte of no text, one that is cut off, a zero in two bytes, half of a pair, and too large.
  let no_text: [&[u8]; 5] = [
    b"\xff",
    b"a\xc3",
    b"\xc0\x80",
    b"\xed\xa0\x80",
    b"\xf4\x90\x80\x80",
  ];
  for bytes in no_text {
    assert_eq!(str::decode(bytes), Err(Invalid::new("no UTF-8")));
  }
}

#[test]
#[should_panic(expected = "no valid value: it has not the length of its type")]
fn bytes_that_were_never_taken() {
  // SAFETY: `decode` refuses these bytes. `u32` has the implementation of the trait, which looks again.
  let _ = unsafe { u32::decode_unchecked(b"abc") };
}

/// A key of two parts, by number and name.
struct Person;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PersonRef<'a> {
  id: u64,
  name: &'a str,
}

impl Stored for Person {
  type View<'a> = PersonRef<'a>;
  const ORDERED: bool = true;

  fn size(view: &PersonRef<'_>) -> usize {
    8 + view.name.len()
  }

  fn encode(view: &PersonRef<'_>, mut out: Out<'_>) -> Result<(), Invalid> {
    u64::encode(&view.id, out.part())?;
    str::encode(&view.name, out)
  }

  fn decode(bytes: &[u8]) -> Result<PersonRef<'_>, Invalid> {
    let (id, name) = bytes.split_at_checked(8).ok_or(Invalid::new("no number"))?;
    Ok(PersonRef {
      id: u64::decode(id)?,
      name: str::decode(name)?,
    })
  }
}

#[test]
fn a_key_of_two_parts() {
  let person = |id, name| PersonRef { id, name };
  let people = [
    person(1, "Bob"),
    person(300, ""),
    person(1, "Ada"),
    person(2, "Ada"),
  ];
  assert_eq!(stored::<Person>(&people), Ok(()));
  assert_eq!(ordered::<Person>(&people), Ok(()));
  is::<Person>(person(300, "Ada"), b"\0\0\0\0\0\0\x01\x2cAda");
  assert!(Person::decode(b"\0\0\0").is_err() && Person::decode(b"\0\0\0\0\0\0\0\0\xff").is_err());
}

/// A key that has to be written before one can look for it, and can be a long one.
struct Repeated;

impl Stored for Repeated {
  type View<'a> = (u8, usize);

  fn size(&(_, len): &(u8, usize)) -> usize {
    len
  }

  fn encode(&(byte, len): &(u8, usize), mut out: Out<'_>) -> Result<(), Invalid> {
    out.zeros(len)?.fill(byte);
    Ok(())
  }

  fn decode(bytes: &[u8]) -> Result<(u8, usize), Invalid> {
    let byte = bytes.first().ok_or(Invalid::new("nothing"))?;
    Ok((*byte, bytes.len()))
  }
}

#[test]
fn a_long_key_goes_to_the_heap_if_there_is_one() {
  let sum = |view| with_bytes::<Repeated, _>(&view, |bytes| (bytes.len(), bytes.last().copied()));
  assert_eq!(sum((7, 0)), Ok((0, None)));
  assert_eq!(sum((7, 256)), Ok((256, Some(7))));
  if cfg!(any(feature = "std", feature = "alloc")) {
    assert_eq!(sum((7, 257)), Ok((257, Some(7))));
  } else {
    assert_eq!(sum((7, 257)), Err(TOO_LONG));
  }
  // No memory has room for it, and nobody aborts.
  assert_eq!(sum((7, usize::MAX)), Err(TOO_LONG));
}
