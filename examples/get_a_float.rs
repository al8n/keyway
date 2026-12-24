#[path = "../spike/map.rs"]
mod map;
#[allow(unused_imports)]
use keyway::Ascend;
use map::*;

fn main() {
  let floats = Map::<f64>::new(Ascend, &[1.5]);
  floats.get(1.5);
}
