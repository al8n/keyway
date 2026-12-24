//! A map that looks everything up by one `Q`, as `indexmap` does. It keeps bytes and compares views.
#![allow(dead_code)]

use std::{
  cmp::Ordering,
  marker::PhantomData,
  ops::{Bound, RangeBounds},
};

use keyway::{Ascend, Comparator, Invalid, Out, Stored, with_bytes};

pub struct Map<K: ?Sized, O = Ascend> {
  keys: Vec<Vec<u8>>,
  order: O,
  of: PhantomData<fn(&K)>,
}

impl<K: Stored + ?Sized, O> Map<K, O> {
  pub fn new(order: O, keys: &[K::View<'_>]) -> Self {
    let mut bytes = Vec::new();
    for key in keys {
      bytes.push(with_bytes::<K, _>(key, <[u8]>::to_vec).unwrap());
    }
    Self {
      keys: bytes,
      order,
      of: PhantomData,
    }
  }

  pub fn get<'m: 'k, 'k, Q: Copy>(&'m self, query: Q) -> Option<K::View<'m>>
  where
    O: Comparator<K::View<'k>, Q>,
  {
    for key in &self.keys {
      let shorter: &'k [u8] = key;
      if self.order.equivalent(K::decode(shorter).unwrap(), query) {
        return K::decode(key).ok();
      }
    }
    None
  }

  pub fn range<'m: 'k, 'k, Q: Copy, R: RangeBounds<Q>>(&'m self, range: R) -> usize
  where
    O: Comparator<K::View<'k>, Q>,
  {
    let mut count = 0;
    for key in &self.keys {
      let key: &'k [u8] = key;
      let side = |query: &Q| self.order.compare(K::decode(key).unwrap(), *query);
      let from = match range.start_bound() {
        Bound::Included(from) => side(from).is_ge(),
        Bound::Excluded(from) => side(from).is_gt(),
        Bound::Unbounded => true,
      };
      let to = match range.end_bound() {
        Bound::Included(to) => side(to).is_le(),
        Bound::Excluded(to) => side(to).is_lt(),
        Bound::Unbounded => true,
      };
      count += usize::from(from && to);
    }
    count
  }
}

/// A key of two parts, and one can look for the number alone.
pub struct Person;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PersonRef<'a> {
  pub id: u64,
  pub name: &'a str,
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

impl keyway::Equivalent<u64> for PersonRef<'_> {
  fn equivalent(&self, id: &u64) -> bool {
    self.id == *id
  }
}

impl keyway::Comparable<u64> for PersonRef<'_> {
  fn compare(&self, id: &u64) -> Ordering {
    self.id.cmp(id)
  }
}

pub fn people() -> Map<Person> {
  let person = |id, name| PersonRef { id, name };
  Map::new(Ascend, &[person(7, "Ada"), person(9, "Cleo")])
}
