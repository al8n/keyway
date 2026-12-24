//! Whoever wants the same type with other lifetimes to be compared cannot say so.
use std::cmp::Ordering;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Pair<'a>(&'a str);

impl<'a, 'b> keyway::Equivalent<Pair<'b>> for Pair<'a> {
  fn equivalent(&self, other: &Pair<'b>) -> bool {
    self.0 == other.0
  }
}

impl<'a, 'b> keyway::Comparable<Pair<'b>> for Pair<'a> {
  fn compare(&self, other: &Pair<'b>) -> Ordering {
    self.0.cmp(other.0)
  }
}

fn main() {}
