use crate::helpers::one;

pub fn call_one() -> i32 {
    one()
}

pub fn call_macro() -> i32 {
    crate::call_twice!(crate::helpers::two)
}
