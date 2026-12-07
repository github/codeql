use quote::quote;
pub fn f(x: proc_macro2::TokenStream) -> proc_macro2::TokenStream {
    quote! { let y = #x + 1; }
}
