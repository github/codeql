macro_rules! inner { ($x:expr) => { $x + 1 }; }
macro_rules! outer { ($x:expr) => { inner!($x) }; }
macro_rules! mk_ty { () => { u32 } }
macro_rules! mk_pat { ($p:pat) => { Some($p) } }
macro_rules! mk_stmt { ($v:ident) => { let $v = 1; let _w = $v; } }
macro_rules! mk_item { ($n:ident) => { fn $n() -> i32 { outer!(1) } } }
include!(concat!(env!("OUT_DIR"), "/gen.rs"));
#[cfg_attr(all(), derive(Debug))]
#[derive(Clone, pm::Named, PartialEq)]
struct S { a: u32 }
#[pm::rewrite]
fn rewritten() {}
mk_item!(made);
fn main() {
    let x: mk_ty!() = 3;
    let y = outer!(x as i32);
    mk_stmt!(v);
    if let mk_pat!(_z) = Some(1) {}
    let q = mac_dep::imported!(y);
    let é = "ünïcode"; let _u = outer!(é.len());
    let _ = (S { a: 1 }.clone() == S { a: 2 }, S::name(), made(), from_out_dir(), rewritten(), generated_by_attr(), v, q);
}
