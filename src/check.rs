//! Holds implementations of the traits against their contracts. For tests.
//!
//! Each function returns the first rule that is broken.

use core::mem::MaybeUninit;

use crate::{
  Comparator, Cursor, Direction, Entry, Equivalentor, Invalid, Key, Order, Stamp, Stop, Stored,
  fill, with_bytes,
};

/// Holds a comparator against its contract, for every two and every three of `keys`.
///
/// Give it keys that are equivalent and not the same.
pub fn comparator<K, C>(comparator: &C, keys: &[K]) -> Result<(), &'static str>
where
  K: Copy,
  C: Comparator<K> + ?Sized,
{
  for &a in keys {
    for &b in keys {
      let side = comparator.compare(a, b);
      if comparator.compare(b, a) != side.reverse() {
        return Err("two keys stand on the same side of each other");
      }
      let same = comparator.equivalent(a, b);
      if side.is_eq() && !same {
        return Err("two keys are equal and not equivalent");
      }
      if comparator.equivalent(b, a) != same {
        return Err("a key is equivalent to one that is not equivalent to it");
      }
      for &c in keys {
        if side.is_gt() || comparator.compare(b, c).is_gt() {
          continue;
        }
        // `b` stands between the two others.
        if comparator.compare(a, c).is_gt() {
          return Err("three keys go round in a circle");
        }
        if comparator.equivalent(a, c) != (same && comparator.equivalent(b, c)) {
          return Err("keys that are equivalent do not stand side by side");
        }
      }
    }
  }
  Ok(())
}

/// Holds a comparator against its contract for things that are no keys, for every one of `queries` and
/// every three of `keys`.
pub fn query<K, Q, C>(comparator: &C, keys: &[K], queries: &[Q]) -> Result<(), &'static str>
where
  K: Copy,
  Q: Copy,
  C: Comparator<K> + Comparator<K, Q> + ?Sized,
{
  let in_front = |a: K, b: K| Comparator::<K, K>::compare(comparator, a, b).is_le();
  let side = |key: K, query: Q| Comparator::<K, Q>::compare(comparator, key, query);
  let same = |key: K, query: Q| Equivalentor::<K, Q>::equivalent(comparator, key, query);
  for &query in queries {
    for &a in keys {
      if side(a, query).is_eq() && !same(a, query) {
        return Err("a key is equal to a query and not equivalent to it");
      }
      for &b in keys.iter().filter(|b| in_front(a, **b)) {
        if side(a, query) > side(b, query) {
          return Err("a key in front of another stands behind it for a query");
        }
        let between = |c: &&K| in_front(a, **c) && in_front(**c, b);
        if same(a, query) && same(b, query) && !keys.iter().filter(between).all(|c| same(*c, query))
        {
          return Err("what a query looks for does not stand side by side");
        }
      }
    }
  }
  Ok(())
}

/// Holds an order against its contract, for every two and every three of `keys`.
///
/// Give it keys that are hard to tell apart: empty ones, prefixes of each other, zeros at the end.
pub fn order<O: Order>(order: &O, keys: &[&[u8]]) -> Result<(), &'static str> {
  if !(1..=255).contains(&order.name().len()) {
    return Err("its name has not 1 to 255 bytes");
  }
  comparator(order, keys)?;
  for &a in keys {
    for &b in keys {
      let side = order.compare(a, b);
      if side.is_eq() != (a == b) || order.equivalent(a, b) != (a == b) {
        return Err("two keys are the same, and their bytes are not");
      }
      match O::BYTES {
        Some(Direction::Up) if side != a.cmp(b) => return Err("it is not the order of the bytes"),
        Some(Direction::Down) if side != b.cmp(a) => {
          return Err("it is not the order of the bytes, turned round");
        }
        _ => {}
      }
      if side.is_lt() {
        if order.summary(a) > order.summary(b) {
          return Err("the summary contradicts the order");
        }
        let separator = order.separator(a, b);
        if order.compare(a, separator).is_ge() || order.compare(separator, b).is_gt() {
          return Err("the separator does not part the keys");
        }
      }
    }
  }
  Ok(())
}

/// Holds a type against its contract, for every one of `views`. They can have 1,024 bytes.
pub fn stored<K: Stored + ?Sized>(views: &[K::View<'_>]) -> Result<(), &'static str> {
  /// Asks `encode` itself, also about a view that has its bytes already.
  fn writes<K: Stored + ?Sized>(view: &K::View<'_>, bytes: &[u8]) -> bool {
    let mut buffer = [MaybeUninit::uninit(); 1024];
    let written = fill(&mut buffer, |out| K::encode(view, out));
    written.is_ok_and(|written| written == bytes)
  }

  for view in views {
    let mut buffer = [MaybeUninit::uninit(); 1024];
    let bytes: Result<&mut [u8], Invalid> = fill(&mut buffer, |mut out| {
      // In the middle of something else, as a part of a key is.
      out.put(b"before")?;
      K::encode(view, out.part())
    });
    let Some(bytes) = bytes.ok().and_then(|bytes| bytes.strip_prefix(b"before")) else {
      return Err("a view cannot be written, or not behind something else");
    };
    if !writes::<K>(view, bytes) {
      return Err("`encode` writes something else each time");
    }
    if bytes.len() > K::size(view) {
      return Err("a view has more bytes than its size");
    }
    if K::as_bytes(view).is_some_and(|other| other != bytes) {
      return Err("`as_bytes` is not what `encode` writes");
    }
    let Ok(read) = K::decode(bytes) else {
      return Err("`decode` refuses what `encode` has written");
    };
    if !writes::<K>(&read, bytes) {
      return Err("`decode` gives another view than `encode` got");
    }
    // SAFETY: `decode` has just taken these bytes.
    #[allow(unsafe_code)]
    let read = unsafe { K::decode_unchecked(bytes) };
    if !writes::<K>(&read, bytes) {
      return Err("`decode_unchecked` gives another view than `decode`");
    }
  }
  Ok(())
}

/// Looks whether the encodings stand in the same order as the views, for every two of `views`.
pub fn ordered<'v, K>(views: &[K::View<'v>]) -> Result<(), &'static str>
where
  K: Stored + ?Sized,
  K::View<'v>: Ord,
{
  for a in views {
    for b in views {
      let side = with_bytes::<K, _>(a, |a| with_bytes::<K, _>(b, |b| a.cmp(b)));
      let Ok(Ok(side)) = side else {
        return Err("a view cannot be written");
      };
      if K::ORDERED && side != a.cmp(b) {
        return Err("the bytes stand in another order than the views");
      }
      if side.is_eq() != a.cmp(b).is_eq() {
        return Err("two views have the same bytes, or one has two encodings");
      }
    }
  }
  Ok(())
}

/// Walks along a cursor in all ways and compares what it finds.
///
/// It takes the entries from the first walk, so the cursor has to be right about them, and it looks
/// for keys beside each of them as well. Put a cursor that has to wait into a
/// [`Blocking`](crate::Blocking) first, and hold it against [`waiting_cursor`] too.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub fn cursor<C, O>(cursor: &mut C, order: &O) -> Result<(), &'static str>
where
  C: Cursor<Need = core::convert::Infallible> + ?Sized,
  O: Order,
{
  use std::vec::Vec;

  type Row = (Vec<u8>, Stamp, Vec<u8>);

  const FAILED: &str = "it fails";

  let row = |entry: Entry<'_>| -> Row {
    let key = entry.key();
    (key.bytes().to_vec(), key.stamp(), entry.bytes().to_vec())
  };
  let stands_on = |cursor: &C, row: Option<&Row>| -> bool {
    let entry = cursor.entry();
    entry.map(|entry| (entry.key().bytes(), entry.key().stamp(), entry.bytes()))
      == row.map(|(key, stamp, bytes)| (key.as_slice(), *stamp, bytes.as_slice()))
  };

  let mut rows: Vec<Row> = Vec::new();
  // Several entries can be the same in all but their bytes, but not so many.
  let mut same = 0;
  cursor.first().map_err(|_| FAILED)?;
  while let Some(entry) = cursor.entry() {
    if let Some((bytes, stamp, _)) = rows.last() {
      let side = Key::new(bytes, *stamp).compare(&entry.key(), order);
      same = if side.is_eq() { same + 1 } else { 0 };
      if side.is_gt() {
        return Err("`next` goes back");
      }
      if same > 1000 {
        return Err("`next` stays where it is");
      }
    }
    rows.push(row(entry));
    cursor.next().map_err(|_| FAILED)?;
  }

  cursor.next().map_err(|_| FAILED)?;
  if !stands_on(cursor, None) {
    return Err("`next` leaves the end");
  }
  for row in rows.iter().rev() {
    cursor.prev().map_err(|_| FAILED)?;
    if !stands_on(cursor, Some(row)) {
      return Err("`prev` does not go back where `next` came from");
    }
  }
  for _ in 0..2 {
    cursor.prev().map_err(|_| FAILED)?;
    if !stands_on(cursor, None) {
      return Err("`prev` leaves the front");
    }
  }
  cursor.next().map_err(|_| FAILED)?;
  if !stands_on(cursor, rows.first()) {
    return Err("`next` does not go from the front to the first entry");
  }
  cursor.last().map_err(|_| FAILED)?;
  if !stands_on(cursor, rows.last()) {
    return Err("`last` does not go to the last entry");
  }

  let mut seek = |bytes: &[u8], stamp: Stamp| -> Result<(), &'static str> {
    let key = Key::new(bytes, stamp);
    // Entries that are the same in all but their bytes are one place.
    let place = rows.partition_point(|(bytes, stamp, _)| {
      let row = Key::new(bytes, *stamp);
      row.compare(&key, order).is_lt()
    });
    cursor.seek_lt(key).map_err(|_| FAILED)?;
    if !stands_on(cursor, place.checked_sub(1).map(|before| &rows[before])) {
      return Err("`seek_lt` does not go to the last entry before the key");
    }
    cursor.seek_ge(key).map_err(|_| FAILED)?;
    if !stands_on(cursor, rows.get(place)) {
      return Err("`seek_ge` does not go to the first entry that is not before the key");
    }
    // Back and forth from here: a cursor over several has to turn all of them.
    cursor.prev().map_err(|_| FAILED)?;
    cursor.next().map_err(|_| FAILED)?;
    if !stands_on(cursor, rows.get(place)) {
      return Err("a step back and a step forth do not end where they began");
    }
    cursor.next().map_err(|_| FAILED)?;
    cursor.prev().map_err(|_| FAILED)?;
    // Behind the last entry the first of these two steps stays, and the second does not.
    if !stands_on(cursor, rows.get(place).or(rows.last())) {
      return Err("a step forth and a step back do not end where they began");
    }
    Ok(())
  };
  seek(&[], Stamp::NEWEST)?;
  for (bytes, stamp, _) in &rows {
    seek(bytes, *stamp)?;
    // In front of all versions of this key, and directly behind this one.
    seek(bytes, Stamp::NEWEST)?;
    seek(bytes, Stamp::from_bits(stamp.to_bits().saturating_sub(1)))?;
    // Three keys beside it that are perhaps not there.
    let mut other = bytes.clone();
    other.push(0);
    seek(&other, *stamp)?;
    if let [start @ .., last] = bytes.as_slice() {
      seek(start, *stamp)?;
      other.truncate(start.len());
      other.push(last.wrapping_add(1));
      seek(&other, *stamp)?;
    }
  }
  Ok(())
}

/// Sends a cursor that has to wait into all directions and loses its patience now and then.
///
/// `rows` are the entries that it goes along. `read` puts what the cursor needs where it looks, and
/// `forget` takes away everything that is there, as a cache does that is full. After a call that has
/// failed the cursor has to stand where [`Cursor`] says, whatever is called next. It has to keep what it
/// was given, also after a call that has succeeded, and it may ask 16 times for one call.
pub fn waiting_cursor<C, O>(
  cursor: &mut C,
  order: &O,
  rows: &[Entry<'_>],
  mut read: impl FnMut(C::Need),
  mut forget: impl FnMut(),
) -> Result<(), &'static str>
where
  C: Cursor + ?Sized,
  O: Order,
{
  const MOST: usize = 16;

  // Numbers that look random and are the same each time.
  let mut state = 1_u64;
  let mut below = |end: usize| {
    state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
    ((state >> 33) % end.max(1) as u64) as usize
  };
  // Where it stands: 0 in front of the first entry, `i + 1` on `rows[i]`, one more behind the last.
  let back = rows.len() + 1;
  let mut at = 0_usize;
  let stands_at =
    |cursor: &C, at: usize| cursor.entry() == at.checked_sub(1).and_then(|i| rows.get(i)).copied();
  for round in 0..50 * back {
    // Each call once at least, also if there is no entry.
    let call = if round < 8 { round } else { below(8) };
    let row = rows.get(below(rows.len()));
    let key = row.map_or(Key::new(b"key", Stamp::NEWEST), Entry::key);
    let stamp = match below(3) {
      0 => key.stamp(),
      1 => Stamp::as_of(key.stamp().seq()),
      _ => Stamp::as_of(below(1 << 20) as u64),
    };
    let key = Key::new(key.bytes(), stamp);
    let place = rows.partition_point(|row| row.key().compare(&key, order).is_lt());
    let (to, if_it_fails) = match call {
      0 => (1, 0),
      1 => (rows.len(), 0),
      2 => (place + 1, 0),
      3 => (place, 0),
      4 | 5 => ((at + 1).min(back), at),
      _ => (at.saturating_sub(1), at),
    };
    let go = |cursor: &mut C| match call {
      0 => cursor.first(),
      1 => cursor.last(),
      2 => cursor.seek_ge(key),
      3 => cursor.seek_lt(key),
      4 | 5 => cursor.next(),
      _ => cursor.prev(),
    };
    // One call of four is given up when it has asked as many times.
    let patience = if below(4) == 0 { below(3) } else { MOST };
    let mut needs = 0;
    let arrived = loop {
      match go(cursor) {
        Ok(()) => break true,
        Err(Stop::Error(_)) => return Err("it fails"),
        Err(Stop::Need(need)) => {
          if !stands_at(cursor, if_it_fails) {
            return Err("it has moved although it has to wait");
          }
          if needs == MOST {
            return Err("it needs again and again what it was given");
          }
          if needs == patience {
            break false;
          }
          needs += 1;
          forget();
          read(need);
        }
      }
    };
    at = if arrived { to } else { if_it_fails };
    if !stands_at(cursor, at) {
      return Err("it does not stand where it was sent");
    }
    // A cursor over several sends all of them again if one has to wait, so each is sent once more
    // from where it is.
    if arrived && call < 4 {
      forget();
      match go(cursor) {
        Ok(()) if stands_at(cursor, at) => {}
        Ok(()) => return Err("the same call again goes somewhere else"),
        Err(Stop::Error(_)) => return Err("it fails"),
        Err(Stop::Need(_)) => {
          return Err("it needs again what it had, after a call that has succeeded");
        }
      }
    }
    if below(3) == 0 {
      forget();
    }
  }
  Ok(())
}

#[cfg(test)]
mod tests;
