#[path = "../spike/with_view.rs"]
mod with_view;
use keyway::{Invalid, Out, Stored};
use std::cell::Cell;

struct Noted;

impl Stored for Noted {
  type View<'a> = (&'a Cell<&'a str>, &'a str);

  fn size(_: &Self::View<'_>) -> usize {
    0
  }

  fn encode(_: &Self::View<'_>, _: Out<'_>) -> Result<(), Invalid> {
    Ok(())
  }

  fn decode(_: &[u8]) -> Result<Self::View<'_>, Invalid> {
    Err(Invalid::new("never"))
  }
}

fn main() {
  let cell = Cell::new("a long one");
  {
    let short = String::from("a text that is gone");
    let query = (&cell, short.as_str());
    let _ = with_view::with_view::<Noted, _, _>(query, |(cell, short)| cell.set(short));
  }
  println!("{}", cell.get());
}
