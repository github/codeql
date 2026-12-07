use pm::test;

#[pm::outer]
fn foo() -> i32 {
    let x = 1;
    x + 1
}

pub fn bar() -> i32 {
    foo() + inner_generated()
}
