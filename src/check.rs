//! Holds implementations of the traits against their contracts. For tests.
//!
//! It finds common mistakes, and passing it proves nothing. Each function returns the first rule that
//! is broken.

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

/// Holds a type against its contract, for every one of `views`.
///
/// Without `std` or `alloc`, each view and its encoding scratch can use at most 1,024 bytes. With
/// `std` or `alloc`, larger views allocate the scratch they declare. `same` says whether a view that
/// was decoded is the one that was encoded.
pub fn stored<'v, K: Stored + ?Sized>(
  views: &[K::View<'v>],
  mut same: impl FnMut(&K::View<'v>, &K::View<'_>) -> bool,
) -> Result<(), &'static str> {
  const MAX: usize = 1024;
  const PREFIX: &[u8] = b"before";
  const STACK: usize = PREFIX.len() + MAX + 1;
  const NO_MEMORY: &str = "a view needs more room than memory has";

  /// Runs `f` with an uninitialised buffer of `cap` bytes, on the stack up to `STACK` and on the
  /// heap above it when `std` or `alloc` is enabled.
  fn with_scratch<R>(cap: usize, f: impl FnOnce(&mut [MaybeUninit<u8>]) -> R) -> Option<R> {
    if cap <= STACK {
      let mut buffer = [MaybeUninit::uninit(); STACK];
      return Some(f(&mut buffer[..cap]));
    }
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      let mut buffer = std::vec::Vec::new();
      buffer.try_reserve_exact(cap).ok()?;
      Some(f(&mut buffer.spare_capacity_mut()[..cap]))
    }
    #[cfg(not(any(feature = "std", feature = "alloc")))]
    {
      None
    }
  }

  /// Asks `encode` itself, also about a view that has its bytes already.
  fn writes<K: Stored + ?Sized>(view: &K::View<'_>, bytes: &[u8], room: usize) -> Option<bool> {
    with_scratch(room, |buffer| {
      fill(buffer, |out| K::encode(view, out)).is_ok_and(|written| written == bytes)
    })
  }

  /// Writes into a buffer with room for `limit` bytes and no more.
  fn fits<K: Stored + ?Sized>(
    view: &K::View<'_>,
    limit: usize,
    bytes: &[u8],
  ) -> Option<Result<(), &'static str>> {
    with_scratch(limit, |buffer| {
      match fill(buffer, |out| K::encode(view, out)) {
        Ok(written) if written == bytes => Ok(()),
        Ok(_) => Err("`encode` writes something else each time"),
        Err(_) => Err("`encode` needs more room than `size` says"),
      }
    })
  }

  /// Checks every encoding rule on `view` using its own `size`, then passes the bytes to `then`.
  fn check_encoding<K: Stored + ?Sized>(
    view: &K::View<'_>,
    expected: Option<&[u8]>,
    mismatch: &'static str,
    then: impl FnOnce(&[u8]) -> Result<(), &'static str>,
  ) -> Result<(), &'static str> {
    let size = K::size(view);
    #[cfg(any(feature = "std", feature = "alloc"))]
    let (probe_room, prefixed_cap) = if size <= MAX {
      (MAX + 1, STACK)
    } else {
      let probe = size.checked_add(1).ok_or(NO_MEMORY)?;
      let prefixed = PREFIX.len().checked_add(probe).ok_or(NO_MEMORY)?;
      (probe, prefixed)
    };
    #[cfg(not(any(feature = "std", feature = "alloc")))]
    let (probe_room, prefixed_cap) = if size <= MAX {
      (MAX + 1, STACK)
    } else {
      (MAX, PREFIX.len() + MAX)
    };

    with_scratch(prefixed_cap, |buffer| {
      let bytes: Result<&mut [u8], Invalid> = fill(buffer, |mut out| {
        // In the middle of something else, as a part of a key is.
        out.put(PREFIX)?;
        K::encode(view, out.part())
      });
      let Some(bytes) = bytes.ok().and_then(|bytes| bytes.strip_prefix(PREFIX)) else {
        #[cfg(not(any(feature = "std", feature = "alloc")))]
        if size > MAX {
          return Err("a view needs more room than this build has");
        }
        return Err("a view cannot be written, or not behind something else");
      };
      if expected.is_some_and(|want| bytes != want) {
        return Err(mismatch);
      }
      if !writes::<K>(view, bytes, probe_room).ok_or(NO_MEMORY)? {
        return Err("`encode` writes something else each time");
      }
      if bytes.len() > size {
        return Err("a view has more bytes than its size");
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      fits::<K>(view, size, bytes).ok_or(NO_MEMORY)??;
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      if size <= MAX {
        fits::<K>(view, size, bytes).ok_or("a view needs more room than this build has")??;
      }
      if K::as_bytes(view).is_some_and(|other| other != bytes) {
        return Err("`as_bytes` is not what `encode` writes");
      }
      then(bytes)
    })
    .ok_or(NO_MEMORY)?
  }

  for view in views {
    check_encoding::<K>(view, None, "", |bytes| {
      let Ok(read) = K::decode(bytes) else {
        return Err("`decode` refuses what `encode` has written");
      };
      if !same(view, &read) {
        return Err("`decode` gives another view than `encode` got");
      }
      check_encoding::<K>(
        &read,
        Some(bytes),
        "`decode` gives another view than `encode` got",
        |_| Ok(()),
      )?;
      // SAFETY: `decode` has just taken these bytes.
      #[allow(unsafe_code)]
      let read = unsafe { K::decode_unchecked(bytes) };
      if !same(view, &read) {
        return Err("`decode_unchecked` gives another view than `decode`");
      }
      check_encoding::<K>(
        &read,
        Some(bytes),
        "`decode_unchecked` gives another view than `decode`",
        |_| Ok(()),
      )?;
      Ok(())
    })?;
  }
  Ok(())
}

/// Looks whether the encodings stand in the same order as the views, for every two of `views`, and
/// whether decoding gives each view back as `same` says.
pub fn ordered<'v, K>(
  views: &[K::View<'v>],
  mut same: impl FnMut(&K::View<'v>, &K::View<'_>) -> bool,
) -> Result<(), &'static str>
where
  K: Stored + ?Sized,
  K::View<'v>: Ord,
{
  for a in views {
    let checked = with_bytes::<K, _>(a, |bytes| {
      let Ok(read) = K::decode(bytes) else {
        return Err("`decode` refuses what `encode` has written");
      };
      if !same(a, &read) {
        return Err("`decode` gives another view than `encode` got");
      }
      let Ok(same_bytes) = with_bytes::<K, _>(&read, |other| other == bytes) else {
        return Err("a view cannot be written");
      };
      if !same_bytes {
        return Err("`decode` gives another view than `encode` got");
      }
      // SAFETY: `decode` has just taken these bytes.
      #[allow(unsafe_code)]
      let read = unsafe { K::decode_unchecked(bytes) };
      if !same(a, &read) {
        return Err("`decode_unchecked` gives another view than `decode`");
      }
      let Ok(same_bytes) = with_bytes::<K, _>(&read, |other| other == bytes) else {
        return Err("a view cannot be written");
      };
      if !same_bytes {
        return Err("`decode_unchecked` gives another view than `decode`");
      }
      Ok(())
    });
    let Ok(checked) = checked else {
      return Err("a view cannot be written");
    };
    checked?;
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
  const NO_MEMORY: &str = "not enough memory to check this cursor";
  const TOO_MANY_AT_SAME_KEY: &str =
    "too many entries at the same key; cannot decide whether `next` moves";
  const MAX_SAME: usize = 1_000;
  const MAX_SAME_KEY: usize = 4_096;
  const MAX_SAME_KEY_BYTES: u64 = 16 * 1024 * 1024;

  fn copy_bytes(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    out.try_reserve_exact(bytes.len()).ok()?;
    out.extend_from_slice(bytes);
    Some(out)
  }

  let row = |entry: Entry<'_>| -> Option<Row> {
    let key = entry.key();
    Some((
      copy_bytes(key.bytes())?,
      key.stamp(),
      copy_bytes(entry.bytes())?,
    ))
  };
  let stands_on = |cursor: &C, row: Option<&Row>| -> bool {
    let entry = cursor.entry();
    entry.map(|entry| (entry.key().bytes(), entry.key().stamp(), entry.bytes()))
      == row.map(|(key, stamp, bytes)| (key.as_slice(), *stamp, bytes.as_slice()))
  };

  let mut rows: Vec<Row> = Vec::new();
  // Entries that nothing tells apart look like a cursor that does not move, and a cursor cycling
  // over payloads at one key would grow `rows` without bound.
  let mut same: usize = 0;
  let mut same_key: usize = 0;
  let mut same_key_bytes: u64 = 0;
  cursor.first().map_err(|_| FAILED)?;
  while let Some(entry) = cursor.entry() {
    if let Some((bytes, stamp, value)) = rows.last() {
      let side = Key::new(bytes, *stamp).compare(&entry.key(), order);
      if side.is_gt() {
        return Err("`next` goes back");
      }
      if side.is_eq() {
        same = if bytes.as_slice() == entry.key().bytes() && value.as_slice() == entry.bytes() {
          same + 1
        } else {
          0
        };
        if same > MAX_SAME {
          return Err("too many identical entries; cannot decide whether `next` moves");
        }
        same_key += 1;
        let entry_bytes = u64::try_from(entry.key().bytes().len())
          .unwrap_or(u64::MAX)
          .saturating_add(u64::try_from(entry.bytes().len()).unwrap_or(u64::MAX));
        same_key_bytes = same_key_bytes.saturating_add(entry_bytes);
        if same_key > MAX_SAME_KEY || same_key_bytes > MAX_SAME_KEY_BYTES {
          return Err(TOO_MANY_AT_SAME_KEY);
        }
      } else {
        same = 0;
        same_key = 0;
        same_key_bytes = 0;
      }
    }
    let oom = if same_key > 0 {
      TOO_MANY_AT_SAME_KEY
    } else {
      NO_MEMORY
    };
    let copied = row(entry).ok_or(oom)?;
    rows.try_reserve(1).map_err(|_| oom)?;
    rows.push(copied);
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
    let before = place.checked_sub(1).map(|i| &rows[i]);
    let before2 = place.checked_sub(2).map(|i| &rows[i]);
    let at = rows.get(place);
    let after = place.checked_add(1).and_then(|i| rows.get(i));

    // `seek_lt` from before the first entry, then straight on with `next`.
    cursor.first().map_err(|_| FAILED)?;
    cursor.prev().map_err(|_| FAILED)?;
    cursor.seek_lt(key).map_err(|_| FAILED)?;
    if !stands_on(cursor, before) {
      return Err("`seek_lt` does not go to the last entry before the key");
    }
    cursor.next().map_err(|_| FAILED)?;
    if !stands_on(cursor, at) {
      return Err("`next` after `seek_lt` does not go where `seek_ge` goes");
    }

    // `seek_lt` from behind the last entry, then straight back with `prev`.
    cursor.last().map_err(|_| FAILED)?;
    cursor.next().map_err(|_| FAILED)?;
    cursor.seek_lt(key).map_err(|_| FAILED)?;
    if !stands_on(cursor, before) {
      return Err("`seek_lt` does not go to the last entry before the key");
    }
    cursor.prev().map_err(|_| FAILED)?;
    if !stands_on(cursor, before2) {
      return Err("`prev` after `seek_lt` does not go to the entry before it");
    }

    // `seek_lt` from the first entry, then straight on with `next`.
    cursor.first().map_err(|_| FAILED)?;
    cursor.seek_lt(key).map_err(|_| FAILED)?;
    if !stands_on(cursor, before) {
      return Err("`seek_lt` does not go to the last entry before the key");
    }
    cursor.next().map_err(|_| FAILED)?;
    if !stands_on(cursor, at) {
      return Err("`next` after `seek_lt` does not go where `seek_ge` goes");
    }

    // `seek_lt` from the last entry, then straight back with `prev`.
    cursor.last().map_err(|_| FAILED)?;
    cursor.seek_lt(key).map_err(|_| FAILED)?;
    if !stands_on(cursor, before) {
      return Err("`seek_lt` does not go to the last entry before the key");
    }
    cursor.prev().map_err(|_| FAILED)?;
    if !stands_on(cursor, before2) {
      return Err("`prev` after `seek_lt` does not go to the entry before it");
    }

    // `seek_ge` from before the first entry, checking every step back and forth.
    cursor.first().map_err(|_| FAILED)?;
    cursor.prev().map_err(|_| FAILED)?;
    cursor.seek_ge(key).map_err(|_| FAILED)?;
    if !stands_on(cursor, at) {
      return Err("`seek_ge` does not go to the first entry that is not before the key");
    }
    // Back and forth from here: a cursor over several has to turn all of them.
    cursor.prev().map_err(|_| FAILED)?;
    if !stands_on(cursor, before) {
      return Err("`prev` after `seek_ge` does not go to the entry before it");
    }
    cursor.next().map_err(|_| FAILED)?;
    if !stands_on(cursor, at) {
      return Err("a step back and a step forth do not end where they began");
    }
    cursor.next().map_err(|_| FAILED)?;
    if !stands_on(cursor, after) {
      return Err("`next` after `seek_ge` does not go to the next entry");
    }
    cursor.prev().map_err(|_| FAILED)?;
    // Behind the last entry the first of these two steps stays, and the second does not.
    if !stands_on(cursor, at.or(rows.last())) {
      return Err("a step forth and a step back do not end where they began");
    }

    // `seek_ge` from behind the last entry, then straight on with `next`.
    cursor.last().map_err(|_| FAILED)?;
    cursor.next().map_err(|_| FAILED)?;
    cursor.seek_ge(key).map_err(|_| FAILED)?;
    if !stands_on(cursor, at) {
      return Err("`seek_ge` does not go to the first entry that is not before the key");
    }
    cursor.next().map_err(|_| FAILED)?;
    if !stands_on(cursor, after) {
      return Err("`next` after `seek_ge` does not go to the next entry");
    }

    // `seek_ge` from the first entry, then straight on with `next`.
    cursor.first().map_err(|_| FAILED)?;
    cursor.seek_ge(key).map_err(|_| FAILED)?;
    if !stands_on(cursor, at) {
      return Err("`seek_ge` does not go to the first entry that is not before the key");
    }
    cursor.next().map_err(|_| FAILED)?;
    if !stands_on(cursor, after) {
      return Err("`next` after `seek_ge` does not go to the next entry");
    }

    // `seek_ge` from the last entry, then straight back with `prev`.
    cursor.last().map_err(|_| FAILED)?;
    cursor.seek_ge(key).map_err(|_| FAILED)?;
    if !stands_on(cursor, at) {
      return Err("`seek_ge` does not go to the first entry that is not before the key");
    }
    cursor.prev().map_err(|_| FAILED)?;
    if !stands_on(cursor, before) {
      return Err("`prev` after `seek_ge` does not go to the entry before it");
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
    let mut other = Vec::new();
    let need = bytes.len().checked_add(1).ok_or(NO_MEMORY)?;
    other.try_reserve_exact(need).map_err(|_| NO_MEMORY)?;
    other.extend_from_slice(bytes);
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

/// Returns the position behind the last entry and how many rounds [`waiting_cursor`] runs.
fn waiting_rounds(entries: usize) -> Result<(usize, usize), &'static str> {
  let back = entries.checked_add(1).ok_or("too many entries")?;
  let rounds = back.checked_mul(50).ok_or("too many entries")?;
  Ok((back, rounds))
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
  let mut below = |end: u64| {
    state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
    (state >> 33) % end.max(1)
  };
  // Where it stands: 0 in front of the first entry, `i + 1` on `rows[i]`, one more behind the last.
  let (back, rounds) = waiting_rounds(rows.len())?;
  let mut at = 0_usize;
  let stands_at =
    |cursor: &C, at: usize| cursor.entry() == at.checked_sub(1).and_then(|i| rows.get(i)).copied();
  for round in 0..rounds {
    // Each call once at least, also if there is no entry.
    let call = if round < 8 { round } else { below(8) as usize };
    let row = rows.get(below(rows.len() as u64) as usize);
    let key = row.map_or(Key::new(b"key", Stamp::NEWEST), Entry::key);
    let stamp = match below(3) {
      0 => key.stamp(),
      1 => Stamp::as_of(key.stamp().seq()),
      _ => Stamp::as_of(below(1_u64 << 20)),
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
    let patience = if below(4) == 0 {
      below(3) as usize
    } else {
      MOST
    };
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
