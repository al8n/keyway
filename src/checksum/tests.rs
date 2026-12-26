use super::{Checksum, Crc32c, go_on, with_table};

/// The examples of RFC 3720, B.4, and the one that all catalogues have.
#[test]
fn it_is_the_checksum_of_the_standard() {
  let up: [u8; 32] = core::array::from_fn(|i| i as u8);
  let down: [u8; 32] = core::array::from_fn(|i| 31 - i as u8);
  let known: [(&[u8], u32); 6] = [
    (b"", 0),
    (b"123456789", 0xe306_9283),
    (&[0; 32], 0x8a91_36aa),
    (&[0xff; 32], 0x62a8_ab43),
    (&up, 0x46dd_794e),
    (&down, 0x113f_db5c),
  ];
  for (bytes, sum) in known {
    assert_eq!(Crc32c.sum(&[bytes]), sum.to_le_bytes(), "{bytes:x?}");
    assert_eq!(!with_table(!0, bytes), sum, "{bytes:x?}");
  }
}

/// The instructions take eight bytes at a time and then one, from wherever the bytes begin.
#[test]
fn the_instructions_say_what_the_table_says() {
  const LEN: usize = if cfg!(miri) { 40 } else { 200 };

  let bytes: [u8; LEN] = core::array::from_fn(|i| (i * i * 31 + i * 7) as u8);
  for from in 0..9 {
    for to in from..=LEN {
      let bytes = &bytes[from..to];
      for crc in [0, !0, 0x1234_5678] {
        assert_eq!(go_on(crc, bytes), with_table(crc, bytes), "{from}..{to}");
      }
    }
  }
}

/// The test above compares the table with itself if the processor has no such instructions. CI runs this
/// one too.
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[test]
#[ignore = "only a processor that has the instructions, and without `std` a build that knows it"]
fn the_processor_has_the_instructions() {
  assert!(super::processor::can());
}

#[test]
fn parts_are_one_piece() {
  let bytes: [u8; 100] = core::array::from_fn(|i| (i * 37) as u8);
  let whole = Crc32c.sum(&[&bytes]);
  for i in 0..bytes.len() {
    let (a, b) = bytes.split_at(i);
    assert_eq!(Crc32c.sum(&[a, b]), whole);
    assert_eq!(Crc32c.sum(&[a, &[], b]), whole);
  }
  assert!(Crc32c.is_sum(&whole, &[&bytes]));
  // Damaged, and cut off.
  assert!(!Crc32c.is_sum(&whole, &[&bytes[1..]]));
  assert!(!Crc32c.is_sum(&whole[..3], &[&bytes]));
  assert!(!Crc32c.is_sum(&[], &[&bytes]));
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn a_pointer_is_what_it_points_to() {
  use std::{boxed::Box, rc::Rc, sync::Arc};

  /// Takes everything.
  struct Blind;

  impl Checksum for Blind {
    type Sum = [u8; 4];

    fn name(&self) -> &str {
      "blind"
    }

    fn sum(&self, _: &[&[u8]]) -> [u8; 4] {
      [7; 4]
    }

    fn is_sum(&self, _: &[u8], _: &[&[u8]]) -> bool {
      true
    }
  }

  fn is_blind<C: Checksum<Sum = [u8; 4]>>(checksum: C) {
    assert_eq!(checksum.name(), "blind");
    assert_eq!(checksum.sum(&[]), [7; 4]);
    assert!(checksum.is_sum(b"", &[]));
  }

  is_blind(&Blind);
  is_blind(Rc::new(Blind));
  is_blind(Arc::new(Blind));
  let any: [Box<dyn Checksum<Sum = [u8; 4]>>; 2] = [Box::new(Blind), Box::new(Blind)];
  any.into_iter().for_each(is_blind);
}
