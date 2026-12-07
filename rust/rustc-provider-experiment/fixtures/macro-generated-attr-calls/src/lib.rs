macro_rules! number {
    ($name:ident, $read:ident, $value:expr) => {
        #[pm::wrap]
        fn $name() -> u32 {
            let reader = 1u32;
            reader.$read($value)
        }
    };
}
number!(a, wrapping_add, 42u32);
number!(b, wrapping_sub, 7u32);
