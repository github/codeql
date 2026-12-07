use proc_macro::TokenStream;

#[proc_macro_attribute]
pub fn outer(_attr: TokenStream, item: TokenStream) -> TokenStream {
    format!("#[test] {item}").parse().unwrap()
}

#[proc_macro_attribute]
pub fn test(_attr: TokenStream, item: TokenStream) -> TokenStream {
    format!("fn inner_generated() -> i32 {{ 42 }} {item}").parse().unwrap()
}
