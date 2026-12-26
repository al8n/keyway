//! What a [`Cursor`] promises, held against one in memory, one that has to wait, and one over several
//! of both. And against the same ones with a mistake in them, so that the checks are checked too.
#![cfg(any(feature = "std", feature = "alloc"))]

use std::{
  array,
  cell::RefCell,
  collections::BTreeSet,
  convert::Infallible,
  iter::{self, Flatten, Once},
};

use keyway::{
  Ascend, Blocking, Cursor, Descend, Entry, Key, Kind, Order, Stamp, Stop, Value, check,
};

/// Numbers that look random and are the same each time.
struct Random(u64);

impl Random {
  fn below(&mut self, end: usize) -> usize {
    self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = self.0;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) % end as u64) as usize
  }
}

type Row = (Vec<u8>, Stamp, Vec<u8>);

fn entry((key, stamp, value): &Row) -> Entry<'_> {
  Entry::new(Key::new(key, *stamp), value)
}

fn sort(rows: &mut [Row], order: &impl Order) {
  rows.sort_by(|a, b| entry(a).key().compare(&entry(b).key(), order));
}

/// Makes `writes` entries for a few keys.
fn rows(writes: usize, keys: usize) -> Vec<Row> {
  let mut random = Random(writes as u64);
  let row = |seq: usize| {
    let key = format!("table/{:03}", random.below(keys)).into_bytes();
    let kind = [Kind::Set, Kind::Set, Kind::Delete][random.below(3)];
    (key, Stamp::new(seq as u64, kind).unwrap(), vec![seq as u8])
  };
  (1..=writes).map(row).collect()
}

/// A cursor over entries in memory. It makes the mistake with the number `WRONG`, or none.
struct Rows<'r, O, const WRONG: u8 = 0> {
  rows: &'r [Row],
  order: O,
  /// 0 in front of the first entry, 1 on it, one more than there are entries behind the last.
  at: usize,
  /// The steps since the last `seek_ge`, if there was one.
  steps: Option<u32>,
  /// Whether the immediately preceding call was `seek_lt`.
  after_seek_lt: bool,
  /// Stale position served by `entry()` when `WRONG == 23` hides a lazy `prev()` after `seek_ge`.
  cached: Option<usize>,
}

impl<'r, O: Order, const WRONG: u8> Rows<'r, O, WRONG> {
  const fn new(rows: &'r [Row], order: O) -> Self {
    Self {
      rows,
      order,
      at: 0,
      steps: None,
      after_seek_lt: false,
      cached: None,
    }
  }

  fn place(&self, key: Key<'_>) -> usize {
    let before = |row: &Row| entry(row).key().compare(&key, &self.order).is_lt();
    self.rows.partition_point(before)
  }

  fn go(&mut self, to: usize) {
    self.at = to.min(self.rows.len() + 1);
  }

  fn step(&mut self, to: usize) {
    self.steps = self.steps.map(|steps| steps + 1);
    if self.steps.map(|steps| steps + 10) != Some(u32::from(WRONG)) {
      self.go(to);
    }
  }
}

type InMemory = Result<(), Stop<Infallible, Infallible>>;

impl<O: Order, const WRONG: u8> Cursor for Rows<'_, O, WRONG> {
  type Need = Infallible;
  type Error = Infallible;

  fn first(&mut self) -> InMemory {
    self.steps = None;
    self.after_seek_lt = false;
    self.cached = None;
    self.go(1);
    Ok(())
  }

  fn last(&mut self) -> InMemory {
    self.steps = None;
    self.after_seek_lt = false;
    self.cached = None;
    self.go(self.rows.len() + usize::from(WRONG == 6));
    Ok(())
  }

  fn seek_ge(&mut self, key: Key<'_>) -> InMemory {
    self.after_seek_lt = false;
    self.cached = None;
    if WRONG == 15 || (WRONG == 21 && self.entry().is_some()) {
      return Ok(());
    }
    if WRONG == 18 {
      return self.next();
    }
    self.steps = Some(0);
    self.go(self.place(key) + 1 + usize::from(WRONG == 8));
    Ok(())
  }

  fn seek_lt(&mut self, key: Key<'_>) -> InMemory {
    self.cached = None;
    if WRONG == 16 || (WRONG == 22 && self.entry().is_some()) {
      return Ok(());
    }
    if WRONG == 19 {
      return self.prev();
    }
    self.steps = None;
    self.after_seek_lt = true;
    let place = self.place(key);
    self.go(if WRONG == 10 && place == 0 {
      self.rows.len() + 1
    } else {
      place + usize::from(WRONG == 7)
    });
    Ok(())
  }

  fn next(&mut self) -> InMemory {
    self.after_seek_lt = false;
    self.cached = None;
    match (WRONG, self.at) {
      (1, 2) => self.go(1),
      (2, at) if at > self.rows.len() => self.go(1),
      (5, 0) | (9, 2) => {}
      (17, _) if self.steps == Some(0) => {}
      (_, at) => self.step(at + 1),
    }
    Ok(())
  }

  fn prev(&mut self) -> InMemory {
    let after_lt = std::mem::replace(&mut self.after_seek_lt, false);
    self.cached = None;
    if WRONG == 23 && self.steps == Some(0) {
      self.cached = Some(self.at);
      self.step(self.at.saturating_sub(1));
      return Ok(());
    }
    match (WRONG, self.at) {
      (3, at) => self.go(at.saturating_sub(2)),
      (4, 0) => self.go(self.rows.len()),
      (20, _) if after_lt => {}
      (_, at) => self.step(at.saturating_sub(1)),
    }
    Ok(())
  }

  fn entry(&self) -> Option<Entry<'_>> {
    let at = self.cached.unwrap_or(self.at);
    self.rows.get(at.checked_sub(1)?).map(entry)
  }
}

#[test]
fn a_cursor_in_memory_cannot_stop() {
  let rows = rows(3, 3);
  let mut cursor = Rows::<_, 0>::new(&rows, Ascend);
  assert_eq!(size_of::<InMemory>(), 0);
  let Ok(()) = cursor.next();
  assert_eq!(cursor.entry(), Some(entry(&rows[0])));

  // Nor can several of them together.
  let mut merge = Merge::new([cursor, Rows::new(&rows, Ascend)], Ascend);
  let Ok(()) = merge.next();
  assert_eq!(merge.entry(), Some(entry(&rows[0])));
}

#[test]
fn a_cursor_in_memory_keeps_the_contract() {
  fn hold<O: Order + Copy>(order: O) {
    for (writes, keys) in [(0, 1), (1, 1), (2, 1), (12, 3), (20, 20)] {
      let mut rows = rows(writes, keys);
      sort(&mut rows, &order);
      let mut cursor = Rows::<_, 0>::new(&rows, order);
      assert_eq!(check::cursor(&mut cursor, &order), Ok(()));
      // A pointer to it is one too, also if nobody knows which one it is.
      assert_eq!(check::cursor(&mut &mut cursor, &order), Ok(()));
      let mut any: Box<dyn Cursor<Need = Infallible, Error = Infallible> + '_> = Box::new(cursor);
      assert_eq!(check::cursor(&mut any, &order), Ok(()));
      assert_eq!(check::cursor(&mut *any, &order), Ok(()));
    }
  }
  hold(Ascend);
  hold(Descend);
}

#[test]
fn mistakes_of_a_cursor_are_found() {
  fn found<const WRONG: u8>() -> &'static str {
    let mut rows = rows(9, 4);
    sort(&mut rows, &Ascend);
    let mut cursor = Rows::<_, WRONG>::new(&rows, Ascend);
    check::cursor(&mut cursor, &Ascend).unwrap_err()
  }
  assert_eq!(found::<1>(), "`next` goes back");
  assert_eq!(found::<2>(), "`next` leaves the end");
  assert_eq!(
    found::<3>(),
    "`prev` does not go back where `next` came from"
  );
  assert_eq!(found::<4>(), "`prev` leaves the front");
  assert_eq!(
    found::<5>(),
    "`next` does not go from the front to the first entry"
  );
  assert_eq!(found::<6>(), "`last` does not go to the last entry");
  assert_eq!(
    found::<7>(),
    "`seek_lt` does not go to the last entry before the key"
  );
  assert_eq!(
    found::<8>(),
    "`seek_ge` does not go to the first entry that is not before the key"
  );
  assert_eq!(
    found::<9>(),
    "too many identical entries; cannot decide whether `next` moves"
  );
  assert_eq!(
    found::<10>(),
    "`next` after `seek_lt` does not go where `seek_ge` goes"
  );
  // Each of the four steps after `seek_ge` can fail to move.
  assert_eq!(
    found::<11>(),
    "`prev` after `seek_ge` does not go to the entry before it"
  );
  assert_eq!(
    found::<12>(),
    "a step back and a step forth do not end where they began"
  );
  assert_eq!(
    found::<13>(),
    "`next` after `seek_ge` does not go to the next entry"
  );
  assert_eq!(
    found::<14>(),
    "a step forth and a step back do not end where they began"
  );
  assert_eq!(
    found::<15>(),
    "`seek_ge` does not go to the first entry that is not before the key"
  );
  assert_eq!(
    found::<16>(),
    "`prev` after `seek_lt` does not go to the entry before it"
  );
  assert_eq!(
    found::<17>(),
    "`next` after `seek_ge` does not go to the next entry"
  );
  assert_eq!(
    found::<18>(),
    "`seek_ge` does not go to the first entry that is not before the key"
  );
  assert_eq!(
    found::<19>(),
    "`seek_lt` does not go to the last entry before the key"
  );
  assert_eq!(
    found::<20>(),
    "`prev` after `seek_lt` does not go to the entry before it"
  );
  assert_eq!(
    found::<21>(),
    "`seek_ge` does not go to the first entry that is not before the key"
  );
  assert_eq!(
    found::<22>(),
    "`seek_lt` does not go to the last entry before the key"
  );
  assert_eq!(
    found::<23>(),
    "`prev` after `seek_ge` does not go to the entry before it"
  );
}

#[test]
fn seek_lt_behind_the_last_entry_is_found() {
  let rows = rows(1, 1);
  let mut cursor = Rows::<_, 10>::new(&rows, Ascend);
  assert_eq!(
    check::cursor(&mut cursor, &Ascend),
    Err("`next` after `seek_lt` does not go where `seek_ge` goes")
  );
}

#[test]
fn noop_seeks_and_immediate_steps_after_seeks_are_found() {
  for (writes, keys) in [(1, 1), (2, 2), (3, 3)] {
    let mut entries = rows(writes, keys);
    sort(&mut entries, &Ascend);
    let mut noop_ge = Rows::<_, 15>::new(&entries, Ascend);
    assert_eq!(
      check::cursor(&mut noop_ge, &Ascend),
      Err("`seek_ge` does not go to the first entry that is not before the key")
    );
    let mut noop_lt = Rows::<_, 16>::new(&entries, Ascend);
    assert_eq!(
      check::cursor(&mut noop_lt, &Ascend),
      Err("`prev` after `seek_lt` does not go to the entry before it")
    );
    let mut stuck_next = Rows::<_, 17>::new(&entries, Ascend);
    assert_eq!(
      check::cursor(&mut stuck_next, &Ascend),
      Err("`next` after `seek_ge` does not go to the next entry")
    );
    let mut ge_as_next = Rows::<_, 18>::new(&entries, Ascend);
    assert_eq!(
      check::cursor(&mut ge_as_next, &Ascend),
      Err("`seek_ge` does not go to the first entry that is not before the key")
    );
    let mut lt_as_prev = Rows::<_, 19>::new(&entries, Ascend);
    assert_eq!(
      check::cursor(&mut lt_as_prev, &Ascend),
      Err("`seek_lt` does not go to the last entry before the key")
    );
    let mut stuck_prev = Rows::<_, 20>::new(&entries, Ascend);
    assert_eq!(
      check::cursor(&mut stuck_prev, &Ascend),
      Err("`prev` after `seek_lt` does not go to the entry before it")
    );
    let mut occupied_noop_ge = Rows::<_, 21>::new(&entries, Ascend);
    assert_eq!(
      check::cursor(&mut occupied_noop_ge, &Ascend),
      Err("`seek_ge` does not go to the first entry that is not before the key")
    );
    let mut occupied_noop_lt = Rows::<_, 22>::new(&entries, Ascend);
    assert_eq!(
      check::cursor(&mut occupied_noop_lt, &Ascend),
      Err("`seek_lt` does not go to the last entry before the key")
    );
    let mut lazy_prev_ge = Rows::<_, 23>::new(&entries, Ascend);
    assert_eq!(
      check::cursor(&mut lazy_prev_ge, &Ascend),
      Err("`prev` after `seek_ge` does not go to the entry before it")
    );
  }
}

#[test]
fn repeated_entries_with_different_payloads_pass() {
  let stamp = Stamp::new(1, Kind::Set).unwrap();
  let same_key: Vec<Row> = (0_u16..1002)
    .map(|i| (b"k".to_vec(), stamp, i.to_le_bytes().to_vec()))
    .collect();
  let mut cursor = Rows::<_, 0>::new(&same_key, Ascend);
  assert_eq!(check::cursor(&mut cursor, &Ascend), Ok(()));

  // Resets when the payload changes, so two runs of identical entries pass.
  let row = |payload: &[u8]| (b"k".to_vec(), stamp, payload.to_vec());
  let mut two_runs = vec![row(b"a"); 501];
  two_runs.push(row(b"b"));
  two_runs.extend(iter::repeat_n(row(b"a"), 500));
  let mut cursor = Rows::<_, 0>::new(&two_runs, Ascend);
  assert_eq!(check::cursor(&mut cursor, &Ascend), Ok(()));
}

#[test]
fn too_many_identical_entries_are_inconclusive() {
  let stamp = Stamp::new(1, Kind::Set).unwrap();
  let identical = vec![(b"k".to_vec(), stamp, b"v".to_vec()); 1002];
  let mut cursor = Rows::<_, 0>::new(&identical, Ascend);
  assert_eq!(
    check::cursor(&mut cursor, &Ascend),
    Err("too many identical entries; cannot decide whether `next` moves")
  );
}

#[test]
fn alternating_payloads_at_the_same_key_are_inconclusive() {
  struct Alternating {
    stamp: Stamp,
    payloads: [Vec<u8>; 2],
    turn: usize,
  }

  impl Cursor for Alternating {
    type Need = Infallible;
    type Error = Infallible;

    fn first(&mut self) -> InMemory {
      self.turn = 0;
      Ok(())
    }

    fn last(&mut self) -> InMemory {
      Ok(())
    }

    fn seek_ge(&mut self, _: Key<'_>) -> InMemory {
      Ok(())
    }

    fn seek_lt(&mut self, _: Key<'_>) -> InMemory {
      Ok(())
    }

    fn next(&mut self) -> InMemory {
      self.turn ^= 1;
      Ok(())
    }

    fn prev(&mut self) -> InMemory {
      self.turn ^= 1;
      Ok(())
    }

    fn entry(&self) -> Option<Entry<'_>> {
      Some(Entry::new(
        Key::new(b"k", self.stamp),
        &self.payloads[self.turn],
      ))
    }
  }

  let stamp = Stamp::new(1, Kind::Set).unwrap();
  // Count budget: cycles over two small payloads at the same key and stamp.
  let mut small = Alternating {
    stamp,
    payloads: [b"a".to_vec(), b"b".to_vec()],
    turn: 0,
  };
  assert_eq!(
    check::cursor(&mut small, &Ascend),
    Err("too many entries at the same key; cannot decide whether `next` moves")
  );

  // Byte budget: cycles over two large payloads and stops before the count limit.
  let mut large = Alternating {
    stamp,
    payloads: [vec![0; 65_536], vec![1; 65_536]],
    turn: 0,
  };
  assert_eq!(
    check::cursor(&mut large, &Ascend),
    Err("too many entries at the same key; cannot decide whether `next` moves")
  );
}

/// Entries on a disk, three in a block. The cache has the numbers of the blocks that are in memory.
struct Table<O> {
  rows: Vec<Row>,
  order: O,
  cache: RefCell<BTreeSet<usize>>,
}

const BLOCK: usize = 3;

impl<O: Order> Table<O> {
  fn new(mut rows: Vec<Row>, order: O) -> Self {
    sort(&mut rows, &order);
    Self {
      rows,
      order,
      cache: RefCell::default(),
    }
  }

  const fn cursor<const WRONG: u8>(&self) -> Blocks<'_, O, WRONG> {
    Blocks {
      table: self,
      at: 0,
      kept: Vec::new(),
      again: None,
    }
  }

  fn read(&self, block: usize) {
    self.cache.borrow_mut().insert(block);
  }

  fn forget(&self) {
    self.cache.borrow_mut().clear();
  }
}

/// A cursor over a table. It looks into the blocks that its last call used, and then into the cache.
/// It makes the mistake with the number `WRONG`, or none.
struct Blocks<'t, O, const WRONG: u8 = 0> {
  table: &'t Table<O>,
  /// As in [`Rows`].
  at: usize,
  /// The blocks that the last call used, and before it has succeeded those of the entry too.
  kept: Vec<usize>,
  /// The place to which the last call has gone, if that was a seek.
  again: Option<usize>,
}

type FromDisk = Result<(), Stop<usize, &'static str>>;

impl<O: Order, const WRONG: u8> Blocks<'_, O, WRONG> {
  /// Returns the number of entries that stand before `key`.
  fn place(&self, key: Key<'_>) -> usize {
    let before = |row: &Row| entry(row).key().compare(&key, &self.table.order).is_lt();
    self.table.rows.partition_point(before)
  }

  /// Goes to the place `to`, if all blocks are there that have entries of `way`. Otherwise it needs
  /// the first that is not, and stands at `if_not`.
  fn go(&mut self, to: usize, way: &[usize], if_not: usize) -> FromDisk {
    if WRONG == 6 {
      return Err(Stop::Error("the disk is gone"));
    }
    let blocks = way.iter().filter(|i| **i < self.table.rows.len());
    let blocks: Vec<usize> = blocks.map(|i| i / BLOCK).collect();
    for block in &blocks {
      if !self.kept.contains(block) {
        if !self.table.cache.borrow().contains(block) {
          self.at = if_not;
          if WRONG == 3 {
            self.kept.clear();
          }
          return Err(Stop::Need(*block));
        }
        self.kept.push(*block);
      }
    }
    self
      .kept
      .retain(|block| WRONG != 2 && blocks.contains(block));
    self.at = to;
    Ok(())
  }

  fn seek(&mut self, to: usize, way: &[usize]) -> FromDisk {
    let to = match self.again {
      Some(place) if WRONG == 5 && place == to => to.saturating_sub(1),
      _ => to,
    };
    let done = self.go(to, way, 0);
    self.again = done.is_ok().then_some(to);
    done
  }
}

impl<O: Order, const WRONG: u8> Cursor for Blocks<'_, O, WRONG> {
  type Need = usize;
  type Error = &'static str;

  fn first(&mut self) -> FromDisk {
    self.again = None;
    self.go(1, &[0], 0)
  }

  fn last(&mut self) -> FromDisk {
    self.again = None;
    let len = self.table.rows.len();
    self.go(len, &[len.wrapping_sub(1)], 0)
  }

  fn seek_ge(&mut self, key: Key<'_>) -> FromDisk {
    let place = self.place(key);
    // The index leads to the block that has the last entry before the key.
    self.seek(place + 1, &[place.saturating_sub(1), place])
  }

  fn seek_lt(&mut self, key: Key<'_>) -> FromDisk {
    let place = self.place(key);
    self.seek(place, &[place, place.wrapping_sub(1)])
  }

  fn next(&mut self) -> FromDisk {
    self.again = None;
    let to = (self.at + 1).min(self.table.rows.len() + 1);
    self.go(to, &[to - 1], if WRONG == 4 { to } else { self.at })
  }

  fn prev(&mut self) -> FromDisk {
    self.again = None;
    let to = self.at.saturating_sub(1);
    let behind = self.at > self.table.rows.len();
    // To go to the last entry in place of one entry back is wrong if that has to wait.
    let if_not = if WRONG == 1 && behind { 0 } else { self.at };
    self.go(to, &[to.wrapping_sub(1)], if_not)
  }

  fn entry(&self) -> Option<Entry<'_>> {
    self.table.rows.get(self.at.checked_sub(1)?).map(entry)
  }
}

/// Holds a cursor over a table against [`check::waiting_cursor`].
fn wait<const WRONG: u8>(table: &Table<Ascend>) -> Result<(), &'static str> {
  let rows: Vec<Entry<'_>> = table.rows.iter().map(entry).collect();
  table.forget();
  check::waiting_cursor(
    &mut table.cursor::<WRONG>(),
    &Ascend,
    &rows,
    |block| table.read(block),
    || table.forget(),
  )
}

#[test]
fn a_cursor_that_has_to_wait_keeps_its_promises() {
  for (writes, keys) in [(0, 1), (1, 1), (3, 3), (4, 2), (20, 6)] {
    let table = Table::new(rows(writes, keys), Ascend);
    assert_eq!(wait::<0>(&table), Ok(()));

    table.forget();
    let mut cursor = Blocking::new(table.cursor::<0>(), |block| {
      table.read(block);
      Ok(())
    });
    assert_eq!(check::cursor(&mut cursor, &Ascend), Ok(()));
  }
}

#[test]
fn mistakes_of_a_cursor_that_has_to_wait_are_found() {
  let found = |waited: Result<(), &'static str>| waited.unwrap_err();
  let table = Table::new(rows(12, 5), Ascend);
  assert_eq!(
    found(wait::<1>(&table)),
    "it does not stand where it was sent"
  );
  assert_eq!(
    found(wait::<2>(&table)),
    "it needs again what it had, after a call that has succeeded"
  );
  assert_eq!(
    found(wait::<3>(&table)),
    "it needs again and again what it was given"
  );
  assert_eq!(
    found(wait::<4>(&table)),
    "it has moved although it has to wait"
  );
  assert_eq!(
    found(wait::<5>(&table)),
    "the same call again goes somewhere else"
  );
  assert_eq!(found(wait::<6>(&table)), "it fails");
}

#[test]
fn a_caller_can_wait_and_can_give_up() {
  let table = Table::new(rows(7, 7), Ascend);
  let mut cursor = Blocking::new(table.cursor::<0>(), |block| {
    if block == 2 {
      return Err("the disk is gone");
    }
    table.read(block);
    Ok(())
  });
  for row in &table.rows[..6] {
    assert_eq!(cursor.next(), Ok(()));
    assert_eq!(cursor.entry(), Some(entry(row)));
  }
  assert_eq!(cursor.next(), Err(Stop::Error("the disk is gone")));
  assert_eq!(cursor.entry(), Some(entry(&table.rows[5])));
  // Without waiting: the caller learns what is needed, and has it read in some other way.
  assert_eq!(cursor.get_mut().next(), Err(Stop::Need(2)));
  table.read(2);
  assert_eq!(cursor.get_ref().at, 6);
  let mut cursor = cursor.into_inner();
  assert_eq!(cursor.next(), Ok(()));
  assert_eq!(cursor.entry(), Some(entry(&table.rows[6])));
}

/// It would go on for ever, and a test that hangs says nothing.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a cursor asks for ever")]
fn a_cursor_that_asks_for_ever_is_stopped() {
  let table = Table::new(rows(1, 1), Ascend);
  // It says that it has read the block, and has not.
  let _ = Blocking::new(table.cursor::<0>(), |_| Ok(())).first();
}

#[test]
fn a_stop_says_what_it_is() {
  let need: Stop<u8, Infallible> = Stop::Need(7);
  assert_eq!(need.map_need(u32::from), Stop::Need(7_u32));
  assert_eq!(need.to_string(), "7 has to be read first");
  let error: Stop<Infallible, std::fmt::Error> = Stop::Error(std::fmt::Error);
  assert_eq!(error.into_error(), std::fmt::Error);
  assert_eq!(error.to_string(), std::fmt::Error.to_string());
}

/// Something that a store is made of. A merge needs one type for all of them.
enum Source<'s, O, const WRONG: u8 = 0> {
  Memory(Rows<'s, O>),
  Table(Blocks<'s, O, WRONG>),
}

impl<O: Order, const WRONG: u8> Cursor for Source<'_, O, WRONG> {
  type Need = usize;
  type Error = &'static str;

  fn first(&mut self) -> FromDisk {
    match self {
      Self::Memory(cursor) => cursor.first().map_err(Stop::never),
      Self::Table(cursor) => cursor.first(),
    }
  }

  fn last(&mut self) -> FromDisk {
    match self {
      Self::Memory(cursor) => cursor.last().map_err(Stop::never),
      Self::Table(cursor) => cursor.last(),
    }
  }

  fn seek_ge(&mut self, key: Key<'_>) -> FromDisk {
    match self {
      Self::Memory(cursor) => cursor.seek_ge(key).map_err(Stop::never),
      Self::Table(cursor) => cursor.seek_ge(key),
    }
  }

  fn seek_lt(&mut self, key: Key<'_>) -> FromDisk {
    match self {
      Self::Memory(cursor) => cursor.seek_lt(key).map_err(Stop::never),
      Self::Table(cursor) => cursor.seek_lt(key),
    }
  }

  fn next(&mut self) -> FromDisk {
    match self {
      Self::Memory(cursor) => cursor.next().map_err(Stop::never),
      Self::Table(cursor) => cursor.next(),
    }
  }

  fn prev(&mut self) -> FromDisk {
    match self {
      Self::Memory(cursor) => cursor.prev().map_err(Stop::never),
      Self::Table(cursor) => cursor.prev(),
    }
  }

  fn entry(&self) -> Option<Entry<'_>> {
    match self {
      Self::Memory(cursor) => cursor.entry(),
      Self::Table(cursor) => cursor.entry(),
    }
  }
}

/// What several sources need at the same time, with the numbers of the sources, so that it can be read
/// at the same time.
///
/// There is always something. So for sources in memory this type has no values, as theirs has none.
struct Needs<N, const SOURCES: usize> {
  first: (usize, N),
  others: [Option<(usize, N)>; SOURCES],
}

impl<N, const SOURCES: usize> IntoIterator for Needs<N, SOURCES> {
  type Item = (usize, N);
  type IntoIter =
    iter::Chain<Once<(usize, N)>, Flatten<array::IntoIter<Option<(usize, N)>, SOURCES>>>;

  fn into_iter(self) -> Self::IntoIter {
    iter::once(self.first).chain(self.others.into_iter().flatten())
  }
}

/// The entries of all sources in one row. The sources stand from the newest to the oldest.
///
/// Two entries can have the same key and the same stamp, if a log is read again whose memtable has
/// become a table already. Then that of the newer source stands in front, both ways.
struct Merge<C, O, const SOURCES: usize> {
  sources: [C; SOURCES],
  order: O,
  at: At,
  /// For each source on which side of the merge's entry it stands: on its first one behind it, or
  /// on its last one before it. Of the source that has the entry it says nothing.
  behind: [bool; SOURCES],
}

#[derive(Clone, Copy)]
enum At {
  Front,
  /// On the entry of this source.
  On(usize),
  Back,
}

type Merged<C, const SOURCES: usize> =
  Result<(), Stop<Needs<<C as Cursor>::Need, SOURCES>, <C as Cursor>::Error>>;

impl<C: Cursor, O: Order, const SOURCES: usize> Merge<C, O, SOURCES> {
  const fn new(sources: [C; SOURCES], order: O) -> Self {
    Self {
      sources,
      order,
      at: At::Front,
      behind: [false; SOURCES],
    }
  }

  /// Moves each source as `step` says. `step` gets the number of the source, the source, and the
  /// side on which it stands, and changes both or neither.
  ///
  /// It goes on after a source that has to wait. So everything that is missing is asked for at once.
  fn each(
    &mut self,
    mut step: impl FnMut(usize, &mut C, &mut bool) -> Result<(), Stop<C::Need, C::Error>>,
  ) -> Merged<C, SOURCES> {
    let mut needs: Option<Needs<C::Need, SOURCES>> = None;
    for (i, (source, behind)) in self.sources.iter_mut().zip(&mut self.behind).enumerate() {
      match step(i, source, behind) {
        Ok(()) => {}
        Err(Stop::Error(error)) => return Err(Stop::Error(error)),
        Err(Stop::Need(need)) => match &mut needs {
          Some(needs) => needs.others[i] = Some((i, need)),
          None => {
            needs = Some(Needs {
              first: (i, need),
              others: array::from_fn(|_| None),
            });
          }
        },
      }
    }
    match needs {
      Some(needs) => Err(Stop::Need(needs)),
      None => Ok(()),
    }
  }

  /// Sends all sources somewhere, and then stands on the first of their entries or on the last.
  fn send(
    &mut self,
    behind: bool,
    mut go: impl FnMut(&mut C) -> Result<(), Stop<C::Need, C::Error>>,
  ) -> Merged<C, SOURCES> {
    // Until all of them are there the merge stands nowhere, and is as new.
    self.at = At::Front;
    self.each(|_, source, side| {
      go(source)?;
      *side = behind;
      Ok(())
    })?;
    self.choose(behind);
    Ok(())
  }

  /// Goes one entry on, or one back. `top` is the source that has the entry of the merge, if there is
  /// one.
  fn step(&mut self, top: Option<usize>, on: bool) -> Merged<C, SOURCES> {
    let go = |source: &mut C| if on { source.next() } else { source.prev() };
    // After a turn the other sources stand on the wrong side. Each is one step away from the right
    // one. If some have to wait, the others know where they are when this is called again, and the
    // entry of the merge is still there.
    self.each(|i, source, behind| {
      if Some(i) != top && *behind != on {
        go(source)?;
        *behind = on;
      }
      Ok(())
    })?;
    self.each(|i, source, behind| {
      if Some(i) == top {
        go(source)?;
        *behind = on;
      }
      Ok(())
    })?;
    self.choose(on);
    Ok(())
  }

  /// Stands on the first of the entries on which the sources stand, or on the last.
  fn choose(&mut self, first: bool) {
    let mut best: Option<(usize, Key<'_>)> = None;
    for (i, source) in self.sources.iter().enumerate() {
      let Some(entry) = source.entry() else {
        continue;
      };
      let key = entry.key();
      // Of two that are the same, that of the newer source stands in front, both ways.
      if best.is_none_or(|(_, best)| key.compare(&best, &self.order).is_lt() == first) {
        best = Some((i, key));
      }
    }
    let at = match best {
      Some((i, _)) => At::On(i),
      None if first => At::Back,
      None => At::Front,
    };
    self.at = at;
  }
}

impl<C: Cursor, O: Order, const SOURCES: usize> Cursor for Merge<C, O, SOURCES> {
  type Need = Needs<C::Need, SOURCES>;
  type Error = C::Error;

  fn first(&mut self) -> Merged<C, SOURCES> {
    self.send(true, C::first)
  }

  fn last(&mut self) -> Merged<C, SOURCES> {
    self.send(false, C::last)
  }

  fn seek_ge(&mut self, key: Key<'_>) -> Merged<C, SOURCES> {
    self.send(true, |source| source.seek_ge(key))
  }

  fn seek_lt(&mut self, key: Key<'_>) -> Merged<C, SOURCES> {
    self.send(false, |source| source.seek_lt(key))
  }

  fn next(&mut self) -> Merged<C, SOURCES> {
    match self.at {
      At::Front => self.first(),
      At::On(top) => self.step(Some(top), true),
      At::Back => Ok(()),
    }
  }

  fn prev(&mut self) -> Merged<C, SOURCES> {
    match self.at {
      At::Front => Ok(()),
      At::On(top) => self.step(Some(top), false),
      // All sources stand behind their last entries. `last` would forget that before it is there.
      At::Back => self.step(None, false),
    }
  }

  fn entry(&self) -> Option<Entry<'_>> {
    match self.at {
      At::On(top) => self.sources[top].entry(),
      At::Front | At::Back => None,
    }
  }
}

/// A store of a memtable and three tables. Some entries are in the memtable and in a table as well.
struct Store<O> {
  order: O,
  memory: Vec<Row>,
  tables: [Table<O>; 3],
  /// All entries. Of two that are the same that of the newer source stands in front.
  rows: Vec<Row>,
}

impl<O: Order + Copy> Store<O> {
  fn new(order: O, writes: usize, keys: usize) -> Self {
    let mut random = Random(7 * writes as u64);
    let mut memory = Vec::new();
    let mut parts: [Vec<Row>; 3] = Default::default();
    for row in rows(writes, keys) {
      let part = random.below(5);
      if part > 2 {
        memory.push(row.clone());
      }
      if part < 4 {
        let (key, stamp, _) = row;
        parts[part % 3].push((key, stamp, b"in a table".to_vec()));
      }
    }
    sort(&mut memory, &order);
    let tables = parts.map(|rows| Table::new(rows, order));
    let mut rows = memory.clone();
    rows.extend(tables.iter().flat_map(|table| table.rows.iter().cloned()));
    sort(&mut rows, &order);
    Self {
      order,
      memory,
      tables,
      rows,
    }
  }

  fn merge<const WRONG: u8>(&self) -> Merge<Source<'_, O, WRONG>, O, 4> {
    let [a, b, c] = self
      .tables
      .each_ref()
      .map(|table| Source::Table(table.cursor()));
    let memory = Source::Memory(Rows::new(&self.memory, self.order));
    Merge::new([memory, a, b, c], self.order)
  }

  fn read(&self, needs: Needs<usize, 4>) {
    for (source, block) in needs {
      self.tables[source - 1].read(block);
    }
  }

  fn wait<const WRONG: u8>(&self) -> Result<(), &'static str> {
    let rows: Vec<Entry<'_>> = self.rows.iter().map(entry).collect();
    self.tables.iter().for_each(Table::forget);
    check::waiting_cursor(
      &mut self.merge::<WRONG>(),
      &self.order,
      &rows,
      |needs| self.read(needs),
      || self.tables.iter().for_each(Table::forget),
    )
  }
}

#[test]
fn a_merge_keeps_the_contract_if_its_sources_do() {
  fn hold<O: Order + Copy>(order: O) {
    let stores: &[(usize, usize)] = if cfg!(miri) {
      &[(0, 1), (9, 3)]
    } else {
      &[(0, 1), (1, 1), (2, 1), (30, 3), (90, 20), (60, 60)]
    };
    for &(writes, keys) in stores {
      let store = Store::new(order, writes, keys);
      assert_eq!(store.wait::<0>(), Ok(()));

      store.tables.iter().for_each(Table::forget);
      let mut cursor = Blocking::new(store.merge::<0>(), |needs| {
        store.read(needs);
        Ok(())
      });
      assert_eq!(check::cursor(&mut cursor, &order), Ok(()));
      cursor.first().unwrap();
      for row in &store.rows {
        assert_eq!(cursor.entry(), Some(entry(row)));
        cursor.next().unwrap();
      }
      assert_eq!(cursor.entry(), None);
      for row in store.rows.iter().rev() {
        cursor.prev().unwrap();
        assert_eq!(cursor.entry(), Some(entry(row)));
      }
    }
  }
  hold(Ascend);
  hold(Descend);
}

/// Returns how often a merge asks for one call at most, with a cache that has room for what was read
/// last.
fn most_needs<const WRONG: u8>(store: &Store<Ascend>) -> usize {
  store.tables.iter().for_each(Table::forget);
  let mut merge = store.merge::<WRONG>();
  let mut asks = |key| {
    for asked in 0..100 {
      let Err(Stop::Need(needs)) = merge.seek_ge(key) else {
        return asked;
      };
      store.tables.iter().for_each(Table::forget);
      store.read(needs);
    }
    100
  };
  // Not in their order: then the blocks of the last call would often be the right ones.
  let rows = &store.rows;
  let keys = (0..rows.len()).map(|i| entry(&rows[i * 31 % rows.len()]).key());
  keys.map(&mut asks).max().unwrap()
}

/// Each source needs two blocks at most, so the merge asks twice at most. If they let go of their blocks
/// when they are there, they take turns: one has what it needs, and the others need theirs again.
#[test]
fn a_merge_asks_for_ever_if_its_sources_let_go() {
  let store = Store::new(Ascend, 20, 20);
  assert_eq!(most_needs::<0>(&store), 2);
  assert_eq!(most_needs::<2>(&store), 100);
  assert!(store.wait::<2>().is_err());
}

/// A log is read again although its memtable has become a table. Then two sources have the same entry,
/// and both directions have to give the same row.
#[test]
fn the_newer_source_stands_in_front() {
  let stamp = Stamp::new(7, Kind::Pointer).unwrap();
  let row = |value: &[u8]| (b"k".to_vec(), stamp, value.to_vec());
  let (new, old) = ([row(b"from the log")], [row(b"from a table")]);
  let sources = [&new, &old].map(|rows| Rows::<_, 0>::new(rows, Ascend));
  let mut merge = Merge::new(sources, Ascend);
  let Ok(()) = merge.seek_ge(Key::as_of(b"k", 7));
  assert_eq!(
    merge.entry().unwrap().value(),
    Some(Value::Pointer(b"from the log"))
  );
  let Ok(()) = merge.last();
  assert_eq!(merge.entry().unwrap().bytes(), b"from a table");
  let Ok(()) = merge.prev();
  assert_eq!(merge.entry().unwrap().bytes(), b"from the log");
}
