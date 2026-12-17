include!("generated/items.rs");

mod from_out_dir {
    include!(concat!(env!("OUT_DIR"), "/generated_by_include_test.rs"));
}

fn main() {
    child::child_fn();
    leaf::leaf_fn();
    from_out_dir::out_fn();
}
