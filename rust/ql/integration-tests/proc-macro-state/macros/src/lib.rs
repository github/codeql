//! Mimics `enum_dispatch`, which records trait definitions in process-global state when expanding
//! the trait attribute and reads them back when expanding the enum attribute.
extern crate proc_macro;

use proc_macro::{Delimiter, TokenStream, TokenTree};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

/// Maps trait names to their method name and signature.
static TRAIT_METHODS: Mutex<BTreeMap<String, (String, String)>> = Mutex::new(BTreeMap::new());

fn ident_after(tokens: &[TokenTree], keyword: &str) -> Option<String> {
    tokens
        .windows(2)
        .find(|w| matches!(&w[0], TokenTree::Ident(i) if i.to_string() == keyword))
        .map(|w| w[1].to_string())
}

fn body(tokens: &[TokenTree]) -> Vec<TokenTree> {
    tokens
        .iter()
        .find_map(|t| match t {
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => {
                Some(g.stream().into_iter().collect())
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// Expects a trait with a single `fn name(&self) -> Type;` method.
#[proc_macro_attribute]
pub fn register(_: TokenStream, item: TokenStream) -> TokenStream {
    pause();
    let tokens: Vec<_> = item.clone().into_iter().collect();
    let name = ident_after(&tokens, "trait").unwrap();
    let signature: Vec<_> = body(&tokens)
        .into_iter()
        .take_while(|t| !matches!(t, TokenTree::Punct(p) if p.as_char() == ';'))
        .collect();
    let method = ident_after(&signature, "fn").unwrap();
    let signature = TokenStream::from_iter(signature).to_string();
    TRAIT_METHODS
        .lock()
        .unwrap()
        .insert(name, (method, signature));
    item
}

/// Implements the registered trait for an enum of single-field tuple variants, if this process
/// has seen the trait.
#[proc_macro_attribute]
pub fn dispatch(attr: TokenStream, item: TokenStream) -> TokenStream {
    pause();
    let trait_name = attr.to_string();
    let Some((method, signature)) = TRAIT_METHODS.lock().unwrap().get(&trait_name).cloned() else {
        return item;
    };
    let tokens: Vec<_> = item.clone().into_iter().collect();
    let name = ident_after(&tokens, "enum").unwrap();
    let arms: String = body(&tokens)
        .iter()
        .filter_map(|t| match t {
            TokenTree::Ident(variant) => Some(format!(
                "{name}::{variant}(x) => {trait_name}::{method}(x),"
            )),
            _ => None,
        })
        .collect();
    let mut ret = item;
    ret.extend(
        format!("impl {trait_name} for {name} {{ {signature} {{ match self {{ {arms} }} }} }}")
            .parse::<TokenStream>()
            .unwrap(),
    );
    ret
}

/// Makes concurrent expansions overlap, so that a server pool would spread them across servers.
fn pause() {
    std::thread::sleep(Duration::from_millis(20));
}

#[proc_macro_attribute]
pub fn slow(_: TokenStream, item: TokenStream) -> TokenStream {
    pause();
    item
}
