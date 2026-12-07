use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use syn::parse::{Parse, ParseStream};
use syn::{braced, Attribute, Signature, Visibility};

struct F { stmts: Vec<TokenStream> }
impl Parse for F {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let _ = input.call(Attribute::parse_outer)?;
        let _: Visibility = input.parse()?;
        let _: Signature = input.parse()?;
        let content;
        let _ = braced!(content in input);
        let _ = Attribute::parse_inner(&content)?;
        let mut buf = TokenStream::new();
        let mut stmts = Vec::new();
        while !content.is_empty() {
            if let Some(semi) = content.parse::<Option<syn::Token![;]>>()? {
                semi.to_tokens(&mut buf);
                stmts.push(buf);
                buf = TokenStream::new();
                continue;
            }
            buf.extend([content.parse::<TokenTree>()?]);
        }
        if !buf.is_empty() { stmts.push(buf); }
        Ok(F { stmts })
    }
}

#[proc_macro_attribute]
pub fn probe(_a: proc_macro::TokenStream, item: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let f: F = syn::parse(item.clone()).unwrap();
    let d: Vec<String> = f.stmts.iter().map(|s| {
        let v: Vec<String> = s.clone().into_iter().map(|t| match &t {
            TokenTree::Group(g) => format!("G{:?}", g.delimiter()),
            t => t.to_string(),
        }).collect();
        v.join(" ")
    }).collect();
    let s = d.join(" | ");
    let mut out: TokenStream = item.into();
    out.extend(quote::quote! { const PROBE: &str = #s; });
    out.into()
}
