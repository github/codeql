macro_rules! emit {
    (attrs: { $(#$a:tt)* } $(#$b:tt)* $v:vis struct $i:ident { $($f:tt)* }) => {
        $(#$a)* $(#$b)* $v struct $i { $($f)* }
    };
}
macro_rules! s2 {
    ($(#$attr:tt)* $pub:vis struct $i:ident { $($field:tt)* }) => (
        emit! {
            attrs: {
                #[repr(C)]
                #[::core::prelude::v1::derive(
                    ::core::clone::Clone,
                    ::core::marker::Copy,
                    ::core::fmt::Debug,
                )]
            }
            $(#$attr)* $pub struct $i { $($field)* }
        }
    );
}
s2! {
    pub struct Foo {
        pub a: u32,
    }
}
#[::core::prelude::v1::derive(Clone, Debug)]
pub struct Bar;
