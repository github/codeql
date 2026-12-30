use std::{env, fs, path::PathBuf};

fn main() {
    let generated = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("src/generated");
    fs::write(
        generated.join("items.rs"),
        "pub mod child;\ninclude!(\"nested/more.rs\");\n",
    )
    .unwrap();
    fs::write(generated.join("nested/more.rs"), "pub mod leaf;\n").unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("generated_by_include_test.rs"),
        "pub fn out_fn() {}\n",
    )
    .unwrap();
    println!("cargo:rerun-if-changed=build.rs");
}
