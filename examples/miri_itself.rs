#[path = "../spike/with_view.rs"]
mod with_view;
use keyway::{Invalid, Out, Stored};
use std::cell::Cell;

struct Noted;

impl Stored for Noted {
  type View<'a> = &'a (Cell<&'a str>, String);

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
  let mut one = (Cell::new("a long one"), String::from("a text that moves"));
  let _ = with_view::with_view::<Noted, _, _>(&one, |view| view.0.set(&view.1));
  one.1 = String::from("another one");
  println!("{}", one.0.get());
}
