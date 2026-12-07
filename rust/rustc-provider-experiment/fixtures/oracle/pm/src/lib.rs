use proc_macro::{TokenStream, TokenTree};
#[proc_macro_attribute]
pub fn rewrite(_a: TokenStream, item: TokenStream) -> TokenStream {
    let mut s = item.to_string();
    s.push_str(" fn generated_by_attr() -> u32 { inner!(41) }");
    s.parse().unwrap()
}
#[proc_macro_derive(Named)]
pub fn named(item: TokenStream) -> TokenStream {
    let mut it = item.into_iter();
    let mut name = String::new();
    while let Some(t) = it.next() {
        if let TokenTree::Ident(i) = &t { if i.to_string() == "struct" { name = it.next().unwrap().to_string(); break; } }
    }
    format!("impl {name} {{ pub fn name() -> &'static str {{ stringify!({name}) }} }}").parse().unwrap()
}
