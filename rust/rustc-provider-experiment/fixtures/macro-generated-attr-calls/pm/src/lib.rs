use proc_macro::*;
#[proc_macro_attribute]
pub fn wrap(_a: TokenStream, item: TokenStream) -> TokenStream {
    // re-emit the item unchanged, plus a call-site token stream
    let mut out: TokenStream = "#[allow(unused)]".parse().unwrap();
    out.extend(item);
    out
}
