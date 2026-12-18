extern crate proc_macro;

#[proc_macro]
pub fn generate(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    format!("pub fn from_{input}() -> u32 {{ 42 }}").parse().unwrap()
}
