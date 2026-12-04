#[macro_export]
macro_rules! call_twice {
    ($f:path) => {
        $f() + $f()
    };
}

pub fn one() -> i32 {
    1
}

pub fn two() -> i32 {
    crate::caller::call_one()
}
