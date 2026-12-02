use proc_macro::TokenStream;
use quote::quote;

#[proc_macro_attribute]
pub fn add_marker(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let item = syn::parse_macro_input!(item as syn::Item);
    quote! {
        #item
        pub fn marker() {}
    }
    .into()
}
