macro_rules! twice { ($e:expr) => { $e * 2 } }
#[derive(Debug, Clone, PartialEq)]
pub struct P { pub x: i32 }
pub fn f(p: &P) -> i32 { twice!(p.x) + format!("{:?}", p).len() as i32 }
#[cfg(test)] mod tests { #[test] fn t() { assert_eq!(super::f(&super::P{x:1}), 2 + 9); } }
pub fn bad() -> i32 { "no" }
