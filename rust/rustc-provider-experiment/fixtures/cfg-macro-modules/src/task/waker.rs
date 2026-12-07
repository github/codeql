cfg_trace! {
    macro_rules! trace {
        ($header:expr, $op:expr) => {
            println!("{:?} {}", $header, $op);
        }
    }
}

cfg_not_trace! {
    macro_rules! trace {
        ($header:expr, $op:expr) => {
            // noop
            let _ = &$header;
        }
    }
}

pub fn clone_it(p: *const u8) -> u8 {
    #[cfg_attr(not(all(tokio_unstable, feature = "tracing")), expect(unused_unsafe))]
    unsafe {
        trace!(p, "waker.clone");
    }
    0
}
