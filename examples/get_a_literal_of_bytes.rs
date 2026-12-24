#[path = "../spike/map.rs"]
mod map;
#[allow(unused_imports)]
use keyway::Ascend;
use map::*;

fn main() {
  let bytes = Map::<[u8]>::new(Ascend, &[b"key"]);
  bytes.get(b"key");
}
