#[path = "../spike/map.rs"]
mod map;
#[path = "../spike/with_view.rs"]
mod with_view;
use map::*;
use with_view::exact;

fn main() {
  let text = String::from("text");
  assert_eq!(exact::<str, _, _>(text.as_str(), str::len), Ok(4));
  assert_eq!(exact::<u64, _, _>(7, |view| view + 1), Ok(8));
  let ada = PersonRef { id: 7, name: &text };
  assert_eq!(exact::<Person, _, _>(ada, |view| view.name.len()), Ok(4));
  assert_eq!(exact::<Person, _, _>(7_u64, |view| view.name.len()), Err(7));
}
