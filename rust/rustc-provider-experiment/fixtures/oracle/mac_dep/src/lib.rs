#[macro_export]
macro_rules! imported { ($e:expr) => { $crate::twice($e) }; }
pub fn twice(x: i32) -> i32 { x * 2 }
