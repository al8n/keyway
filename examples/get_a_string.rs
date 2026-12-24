#[path = "../spike/map.rs"]
mod map;
#[allow(unused_imports)]
use keyway::Ascend;
use map::*;

fn main() {
  let names = Map::<String>::new(Ascend, &["a", "b"]);
  names.get(&String::from("b"));
}
