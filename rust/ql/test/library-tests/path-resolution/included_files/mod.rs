mod direct {
    include!("included/items.md");
}

mod computed {
    include!(concat!("included/", "computed.md"));
}

mod escaped {
    include!("included/esc\x61ped.md");
}

fn main() {
    direct::child::child_fn();
    direct::renamed::renamed_fn();
    direct::leaf::leaf_fn();
    computed::computed_fn();
    escaped::escaped_fn();
}
