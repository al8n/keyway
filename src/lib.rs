#![doc = include_str!("../README.md")]
#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(docsrs, allow(unused_attributes))]
#![deny(missing_docs, unsafe_code)]

#[cfg(all(not(feature = "std"), feature = "alloc"))]
extern crate alloc as std;

#[cfg(feature = "std")]
extern crate std;

pub mod check;

// `unsafe` code is allowed where it is needed, and nowhere else.
#[allow(unsafe_code)]
mod checksum;
mod cursor;
mod key;
mod order;
#[allow(unsafe_code)]
mod out;
#[allow(unsafe_code)]
mod stored;

pub use checksum::{Checksum, Crc32c};
pub use cursor::{Blocking, Cursor, Stop};
#[doc(inline)]
pub use equivalent_flipped::{Comparable, Equivalent};
pub use key::{Entry, Key, Kind, Stamp, Value};
pub use order::{Ascend, Comparator, Descend, Direction, Equivalentor, Natural, Order};
pub use out::{Invalid, Out, fill};
pub use stored::{Stored, with_bytes};
