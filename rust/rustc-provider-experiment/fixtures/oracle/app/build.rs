fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(format!("{out}/gen.rs"), "pub fn from_out_dir() -> i32 { outer!(5) }\n").unwrap();
}
