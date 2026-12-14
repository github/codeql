use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .parent()
        .unwrap()
        .to_path_buf();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let included = root.join("include_cases/foo/nested/more.rs");
    let contents = format!("include!(r###\"{}\"###);\n", included.display());

    fs::write(out.join("absolute.rs"), contents).unwrap();
    fs::write(out.join("nested.rs"), "include!(\"absolute.rs\");\n").unwrap();

    println!("cargo:rerun-if-changed=../include_cases/foo/nested/more.rs");
}
