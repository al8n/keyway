//! How damage is found.

/// Computes checksums of what a log or a table has written.
///
/// One that is wrong refuses what is whole, or takes what is damaged. What stands in a file is not to
/// be trusted with a safety argument, whatever its checksum says.
pub trait Checksum {
  /// The bytes of a checksum, as a file has them: an array as long as they are, `[u8; 4]` for 32
  /// bits.
  type Sum: AsRef<[u8]> + Copy + Eq;

  /// What a file calls this checksum, in 1 to 255 bytes. A file that names another one is refused.
  fn name(&self) -> &str;

  /// Returns the checksum of `parts`, as if they stood one behind the other.
  fn sum(&self, parts: &[&[u8]]) -> Self::Sum;

  /// Returns whether `sum` is the checksum of `parts`.
  #[inline]
  fn is_sum(&self, sum: &[u8], parts: &[&[u8]]) -> bool {
    self.sum(parts).as_ref() == sum
  }
}

/// A pointer is what it points to, also if nobody knows which checksum that is:
/// `Box<dyn Checksum<Sum = [u8; 4]>>`.
macro_rules! pointers {
  ($($(#[$cfg:meta])* $pointer:ty;)+) => {$(
    $(#[$cfg])*
    impl<C: Checksum + ?Sized> Checksum for $pointer {
      type Sum = C::Sum;

      #[inline]
      fn name(&self) -> &str {
        C::name(self)
      }

      #[inline]
      fn sum(&self, parts: &[&[u8]]) -> C::Sum {
        C::sum(self, parts)
      }

      #[inline]
      fn is_sum(&self, sum: &[u8], parts: &[&[u8]]) -> bool {
        C::is_sum(self, sum, parts)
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

/// CRC-32C, the checksum of iSCSI, ext4, LevelDB and RocksDB: 32 bits, the lowest byte first.
///
/// On `x86_64` with SSE 4.2 and on `aarch64` with its CRC instructions, the processor computes it
/// itself, eight bytes at a time. Without `std` nobody can ask the processor, so there it depends on
/// the target features of the build. All other targets, including 32-bit processors, take a table,
/// which is much slower.
///
/// ```
/// use keyway::{Checksum, Crc32c};
///
/// let sum = Crc32c.sum(&[b"1234", b"56789"]);
/// assert_eq!(sum, 0xe306_9283_u32.to_le_bytes());
/// assert!(Crc32c.is_sum(&sum, &[b"123456789"]));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crc32c;

impl Checksum for Crc32c {
  type Sum = [u8; 4];

  #[inline]
  fn name(&self) -> &str {
    "crc32c"
  }

  #[inline]
  fn sum(&self, parts: &[&[u8]]) -> [u8; 4] {
    let mut crc = !0;
    for part in parts {
      crc = go_on(crc, part);
    }
    (!crc).to_le_bytes()
  }
}

#[inline]
fn go_on(crc: u32, bytes: &[u8]) -> u32 {
  #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
  if processor::can() {
    // SAFETY: The processor has the instructions, and nothing else is asked for.
    return unsafe { processor::go_on(crc, bytes) };
  }
  with_table(crc, bytes)
}

#[cfg(target_arch = "x86_64")]
mod processor {
  use core::arch::x86_64::{_mm_crc32_u8, _mm_crc32_u64};

  /// Whether the processor has the instructions that [`go_on`] uses.
  #[inline]
  pub(super) fn can() -> bool {
    #[cfg(feature = "std")]
    {
      std::arch::is_x86_feature_detected!("sse4.2")
    }
    #[cfg(not(feature = "std"))]
    {
      cfg!(target_feature = "sse4.2")
    }
  }

  #[target_feature(enable = "sse4.2")]
  pub(super) fn go_on(crc: u32, bytes: &[u8]) -> u32 {
    let (words, rest) = bytes.as_chunks::<8>();
    let mut crc = u64::from(crc);
    for word in words {
      crc = _mm_crc32_u64(crc, u64::from_le_bytes(*word));
    }
    // The upper half is 0.
    let mut crc = crc as u32;
    for byte in rest {
      crc = _mm_crc32_u8(crc, *byte);
    }
    crc
  }
}

#[cfg(target_arch = "aarch64")]
mod processor {
  use core::arch::aarch64::{__crc32cb, __crc32cd};

  /// Whether the processor has the instructions that [`go_on`] uses.
  #[inline]
  pub(super) fn can() -> bool {
    #[cfg(feature = "std")]
    {
      std::arch::is_aarch64_feature_detected!("crc")
    }
    #[cfg(not(feature = "std"))]
    {
      cfg!(target_feature = "crc")
    }
  }

  #[target_feature(enable = "crc")]
  pub(super) fn go_on(mut crc: u32, bytes: &[u8]) -> u32 {
    let (words, rest) = bytes.as_chunks::<8>();
    for word in words {
      crc = __crc32cd(crc, u64::from_le_bytes(*word));
    }
    for byte in rest {
      crc = __crc32cb(crc, *byte);
    }
    crc
  }
}

fn with_table(crc: u32, bytes: &[u8]) -> u32 {
  bytes.iter().fold(crc, |crc, byte| {
    TABLE[usize::from(crc as u8 ^ byte)] ^ (crc >> 8)
  })
}

/// What one byte does to a checksum.
static TABLE: [u32; 256] = {
  let mut table = [0; 256];
  let mut byte = 0;
  while byte < 256 {
    let mut crc = byte as u32;
    let mut bit = 0;
    while bit < 8 {
      // The polynomial of Castagnoli, its bits turned round.
      crc = if crc & 1 == 1 {
        (crc >> 1) ^ 0x82f6_3b78
      } else {
        crc >> 1
      };
      bit += 1;
    }
    table[byte] = crc;
    byte += 1;
  }
  table
};

#[cfg(test)]
mod tests;
