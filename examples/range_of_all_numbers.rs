#[path = "../spike/map.rs"]
mod map;
#[allow(unused_imports)]
use keyway::Ascend;
use map::*;

fn main() {
  Map::<u64>::new(Ascend, &[1, 7]).range(..);
}
