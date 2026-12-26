//! Looking for something that is no key. The orders of the crate ask the key how it stands to it, and a
//! comparator of one's own answers itself.
#![cfg(any(feature = "std", feature = "alloc"))]

use core::cmp::Ordering;
use std::{rc::Rc, sync::Arc};

use keyway::{
  Ascend, Comparable, Comparator, Descend, Equivalent, Equivalentor, Natural, Order, check,
};

/// A view of one's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Person<'a> {
  id: u64,
  name: &'a str,
}

const fn person(id: u64, name: &str) -> Person<'_> {
  Person { id, name }
}

const PEOPLE: [Person<'_>; 5] = [
  person(9, "Cleo"),
  person(7, "Bob"),
  person(2, "Bob"),
  person(7, "Ada"),
  person(1, ""),
];

/// A person can be looked for by the number.
impl Equivalent<u64> for Person<'_> {
  fn equivalent(&self, id: &u64) -> bool {
    self.id == *id
  }
}

impl Comparable<u64> for Person<'_> {
  fn compare(&self, id: &u64) -> Ordering {
    self.id.cmp(id)
  }
}

/// And by a type of one's own: some numbers one behind the other.
#[derive(Clone, Copy)]
struct Between(u64, u64);

impl Equivalent<Between> for Person<'_> {
  fn equivalent(&self, ids: &Between) -> bool {
    (ids.0..=ids.1).contains(&self.id)
  }
}

impl Comparable<Between> for Person<'_> {
  fn compare(&self, ids: &Between) -> Ordering {
    if self.id < ids.0 {
      Ordering::Less
    } else if self.id > ids.1 {
      Ordering::Greater
    } else {
      Ordering::Equal
    }
  }
}

/// One that is not `Copy`. So one looks for a reference to it.
struct Exactly {
  id: u64,
  name: String,
}

impl Equivalent<&Exactly> for Person<'_> {
  fn equivalent(&self, query: &&Exactly) -> bool {
    Comparable::compare(self, query).is_eq()
  }
}

impl Comparable<&Exactly> for Person<'_> {
  fn compare(&self, query: &&Exactly) -> Ordering {
    let name = self.name.cmp(&query.name);
    self.id.cmp(&query.id).then(name)
  }
}

/// A type of one's own for a view that is somebody else's: texts that begin like this.
#[derive(Clone, Copy)]
struct Prefix<'a>(&'a str);

impl Equivalent<Prefix<'_>> for &str {
  fn equivalent(&self, prefix: &Prefix<'_>) -> bool {
    self.starts_with(prefix.0)
  }
}

impl Comparable<Prefix<'_>> for &str {
  fn compare(&self, prefix: &Prefix<'_>) -> Ordering {
    if self.starts_with(prefix.0) {
      return Ordering::Equal;
    }
    Ord::cmp(*self, prefix.0)
  }
}

/// Holds an order against its contract, for keys and for queries, by itself and behind pointers.
fn holds<K, Q, C>(order: C, keys: &[K], queries: &[Q])
where
  K: Copy,
  Q: Copy,
  C: Comparator<K> + Comparator<K, Q> + Copy,
{
  assert_eq!(check::comparator(&order, keys), Ok(()));
  assert_eq!(check::query(&order, keys, queries), Ok(()));
  assert_eq!(check::query(&&order, keys, queries), Ok(()));
  assert_eq!(check::query(&Box::new(order), keys, queries), Ok(()));
  assert_eq!(check::query(&Rc::new(order), keys, queries), Ok(()));
  assert_eq!(check::query(&Arc::new(order), keys, queries), Ok(()));
}

#[test]
fn a_view_of_ones_own_knows_what_it_can_be_looked_for_by() {
  let ids = [0_u64, 1, 2, 3, 7, 9, 10];
  let some = [
    Between(0, 0),
    Between(2, 7),
    Between(3, 6),
    Between(8, 20),
    Between(0, 99),
  ];
  holds(Ascend, &PEOPLE, &ids);
  holds(Descend, &PEOPLE, &ids);
  holds(Natural, &PEOPLE, &ids);
  holds(Ascend, &PEOPLE, &some);
  holds(Descend, &PEOPLE, &some);
  holds(Natural, &PEOPLE, &some);

  let [ada, eve] = ["Ada", "Eve"].map(|name| Exactly {
    id: 7,
    name: name.to_owned(),
  });
  holds(Ascend, &PEOPLE, &[&ada, &eve]);
  holds(Descend, &PEOPLE, &[&ada, &eve]);
  assert!(Equivalentor::equivalent(&Ascend, person(7, "Ada"), &ada));
}

#[test]
fn a_foreign_view_can_be_looked_for_by_a_type_of_ones_own() {
  let words = ["", "a", "ab", "abc", "b", "ba", "é"];
  let prefixes = ["", "a", "ab", "abd", "b", "c", "é"].map(Prefix);
  holds(Ascend, &words, &prefixes);
  holds(Descend, &words, &prefixes);
  holds(Natural, &words, &prefixes);
}

/// `Less` always means that the key stands in front, whichever way the order goes.
#[test]
fn the_answer_is_turned_round_with_the_order() {
  fn sides<C: Comparator<Person<'static>, u64>>(order: C) -> [Ordering; 3] {
    [2, 7, 9].map(|id| order.compare(person(7, "Ada"), id))
  }
  let up = [Ordering::Greater, Ordering::Equal, Ordering::Less];
  assert_eq!(sides(Ascend), up);
  assert_eq!(sides(Natural), up);
  assert_eq!(sides(Descend), up.map(Ordering::reverse));
}

/// A key is a query like any other, and for bytes that is the order that files rely on.
#[test]
fn a_key_is_a_query_too() {
  fn holds<O: Order>(order: &O, side: Ordering) {
    let keys: [&[u8]; 4] = [b"", b"a", b"a\0", b"b"];
    assert_eq!(check::order(order, &keys), Ok(()));
    assert_eq!(order.compare(keys[1], keys[2]), side);
    assert!(order.equivalent(keys[1], b"a") && !order.equivalent(keys[1], keys[2]));
  }
  holds(&Ascend, Ordering::Less);
  holds(&Descend, Ordering::Greater);
}

/// What a map asks that is searched by keys and by numbers. So its order can be chosen while the program
/// runs.
trait People: for<'a> Comparator<Person<'a>> + for<'a> Comparator<Person<'a>, u64> {}

impl<C> People for C where C: for<'a> Comparator<Person<'a>> + for<'a> Comparator<Person<'a>, u64> {}

/// By name. It can be asked about a number too, and answers in its own way: here a number stands for a
/// name.
struct ByName;

impl Equivalentor<Person<'_>> for ByName {
  fn equivalent(&self, a: Person<'_>, b: Person<'_>) -> bool {
    a == b
  }
}

impl Comparator<Person<'_>> for ByName {
  fn compare(&self, a: Person<'_>, b: Person<'_>) -> Ordering {
    a.name.cmp(b.name).then(a.id.cmp(&b.id))
  }
}

impl Equivalentor<Person<'_>, u64> for ByName {
  fn equivalent(&self, person: Person<'_>, id: u64) -> bool {
    Comparator::compare(self, person, id).is_eq()
  }
}

impl Comparator<Person<'_>, u64> for ByName {
  fn compare(&self, person: Person<'_>, id: u64) -> Ordering {
    person.name.cmp(if id == 7 { "Ada" } else { "Zoe" })
  }
}

#[test]
fn an_order_with_its_queries_can_be_chosen_while_the_program_runs() {
  let all: [(Box<dyn People>, Ordering); 4] = [
    (Box::new(Ascend), Ordering::Equal),
    (Box::new(Descend), Ordering::Equal),
    (Box::new(Natural), Ordering::Equal),
    // It has an answer of its own, and nobody asks the key.
    (Box::new(ByName), Ordering::Greater),
  ];
  for (order, bob) in &all {
    assert_eq!(check::comparator(&**order, &PEOPLE), Ok(()));
    assert_eq!(check::query(&**order, &PEOPLE, &[1_u64, 7, 8]), Ok(()));
    assert_eq!(check::query(order, &PEOPLE, &[1_u64, 7, 8]), Ok(()));
    assert_eq!(Comparator::compare(order, person(7, "Bob"), 7_u64), *bob);
  }

  type Numbers = Arc<dyn for<'a> Comparator<Person<'a>, u64> + Send + Sync>;
  let numbers: [Numbers; 2] = [Arc::new(Ascend), Arc::new(Descend)];
  let [up, down] = numbers.map(|order| Comparator::compare(&order, person(7, "Ada"), 9_u64));
  assert_eq!((up, down), (Ordering::Less, Ordering::Greater));
}
