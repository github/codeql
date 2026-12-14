mod literal {
    include!("includes/literal_outer.rs");
}

mod raw_literal {
    include![r#"includes/literal_outer.rs"#];
}

mod nested_literal {
    include!("includes/nested_literal_outer.rs");
}

mod wrapped {
    include!("includes/wrapped_outer.rs");
}

mod computed {
    include!("includes/computed_outer.rs");
}

mod escaped {
    include!("includes/escaped_outer.rs");
}

mod core_wrapper {
    ::core::include!("includes/core_wrapper.rs");
}

mod std_wrapper {
    std::include!("includes/std_wrapper.rs");
}

// Keep the fallback and incorrect outer-directory candidates in the database.
#[path = "computed/computed_child.rs"]
mod computed_fallback;
#[path = "escaped/escaped_child.rs"]
mod escaped_fallback;
#[path = "includes/computed_child.rs"]
mod computed_outer_candidate;
#[path = "includes/escaped_child.rs"]
mod escaped_outer_candidate;

fn main() {
    literal::literal_child::literal_fn();
    raw_literal::literal_child::literal_fn();
    nested_literal::nested_literal_child::nested_literal_fn();
    wrapped::wrapped_child::wrapped_fn();
    computed::computed_child::computed_fn();
    escaped::escaped_child::escaped_fn();
    core_wrapper::core_child::core_fn();
    std_wrapper::std_child::std_fn();
}
