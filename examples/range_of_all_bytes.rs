#[path = "../spike/map.rs"]
mod map;
#[allow(unused_imports)]
use keyway::Ascend;
use map::*;

fn main() {
  Map::<[u8]>::new(Ascend, &[]).range(..);
}
