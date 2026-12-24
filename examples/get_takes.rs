#[path = "../spike/map.rs"]
mod map;
#[allow(unused_imports)]
use keyway::Ascend;
use map::*;

fn main() {
  let names = Map::<String>::new(Ascend, &["a", "b"]);
  let text = String::from("b");
  assert_eq!(names.get("b"), Some("b"));
  assert_eq!(names.get(text.as_str()), Some("b"));
  assert_eq!(names.range("a".."b"), 1);
  let numbers = Map::<u64>::new(Ascend, &[1, 7]);
  assert_eq!(numbers.get(7), Some(7));
  assert_eq!(numbers.range(2..), 1);
  let ada = PersonRef { id: 7, name: "Ada" };
  let people = people();
  assert_eq!(people.get(ada), Some(ada));
  assert_eq!(people.get(7_u64), Some(ada));
  assert_eq!(people.range(8..=9_u64), 1);
}
