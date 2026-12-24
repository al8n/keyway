//! Names that the program knows: one byte in the map, and a text in the program.
#[path = "../spike/with_view.rs"]
mod with_view;
use keyway::{Invalid, Out, Stored};

struct Color;

impl Stored for Color {
  type View<'a> = &'static str;

  fn size(_: &&'static str) -> usize {
    1
  }

  fn encode(view: &&'static str, mut out: Out<'_>) -> Result<(), Invalid> {
    match *view {
      "red" => out.put(&[0]),
      "green" => out.put(&[1]),
      _ => Err(Invalid::new("no color")),
    }
  }

  fn decode(bytes: &[u8]) -> Result<&'static str, Invalid> {
    match bytes {
      [0] => Ok("red"),
      [1] => Ok("green"),
      _ => Err(Invalid::new("no color")),
    }
  }
}

fn main() {
  let kept: &'static str = {
    let short = String::from("a text that is gone");
    with_view::with_view::<Color, _, _>(short.as_str(), |view| view).unwrap()
  };
  println!("{kept}");
}
