pub mod direct {
    include!("included/items.md");
}

pub mod wrapped {
    macro_rules! wrapper {
        ($path:literal) => {
            ::core::include!($path);
        };
    }

    wrapper!("included/wrapped.rs");
}

pub mod qualified {
    ::std::include!("included/qualified.rs");
}

pub mod computed {
    include!(concat!("included/", "computed.md"));
}

pub mod unrelated {
    macro_rules! other {
        ($path:literal) => {
            pub struct Other;
        };
    }

    other!("not_included.rs");
}

macro_rules! size_expr {
    () => {
        3
    };
}

pub struct Lengths {
    pub bytes: [u8; include_bytes!("included/asset.txt").len()],
    pub text: [u8; include_str!("included/asset.txt").len()],
    pub number: [u8; include!("included/size.rs")],
}

fn main() {}
