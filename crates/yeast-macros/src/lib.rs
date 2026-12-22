//! Generate the two arena payloads from the extractor's YAML schemas.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};
use std::{collections::BTreeSet, env, fs, path::PathBuf};
use syn::{LitStr, parse_macro_input};
use yeast_schema::{FieldType, Schema};

#[proc_macro]
pub fn input_ast(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    generate(&parse_macro_input!(input as LitStr), true).into()
}

#[proc_macro]
pub fn output_ast(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    generate(&parse_macro_input!(input as LitStr), false).into()
}

fn variant(name: &str) -> Ident {
    let mut result = String::new();
    for word in name.split('_').filter(|w| !w.is_empty()) {
        let mut chars = word.chars();
        result.extend(chars.next().unwrap().to_uppercase());
        result.extend(chars);
    }
    format_ident!("{result}")
}

fn field(name: &str) -> Ident {
    let mut snake = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() && !snake.is_empty() {
            snake.push('_');
        }
        snake.push(c.to_ascii_lowercase());
    }
    syn::parse_str(&snake).unwrap_or_else(|_| format_ident!("r#{snake}"))
}

fn generate(path: &LitStr, input: bool) -> TokenStream {
    let file = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join(path.value());
    let yaml = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let schema = match Schema::parse(&yaml) {
        Ok(schema) => schema,
        Err(e) => return syn::Error::new(path.span(), e).to_compile_error(),
    };
    let path = file.to_str().unwrap();
    let mut code = Code::default();
    let mut scalars = BTreeSet::new();
    // Raw corpus dumps order fields by first appearance in the sorted schema.
    let mut order = Vec::new();
    for node in schema.nodes.values() {
        let mut names: Vec<_> = node.fields.keys().collect();
        names.sort_unstable();
        for key in names {
            if !order.contains(&key) {
                order.push(key);
            }
        }
        for f in node.fields.values() {
            if let FieldType::Scalar(scalar) = f.ty {
                scalars.insert(scalar.name());
            }
        }
    }
    let id = if input {
        quote!(yeast::Id)
    } else {
        quote!(yeast::OutputId)
    };
    let nodes = schema
        .nodes
        .iter()
        .map(|(k, n)| (k.as_str(), Some(n)))
        .chain(scalars.into_iter().map(|k| (k, None)));
    for (kind, node) in nodes {
        code.node(kind, node, input, &id, &order);
    }
    let definitions = code.finish(input, &id);
    quote! {
        const _: &str = include_str!(#path);
        #definitions
    }
}

#[derive(Default)]
struct Code {
    structs: Vec<TokenStream>,
    variants: Vec<TokenStream>,
    kinds: Vec<TokenStream>,
    visits: Vec<TokenStream>,
    constructors: Vec<TokenStream>,
    scalars: Vec<TokenStream>,
    views: Vec<TokenStream>,
    accessors: Vec<TokenStream>,
}

impl Code {
    fn node(
        &mut self,
        kind: &str,
        node: Option<&yeast_schema::Node>,
        input: bool,
        id: &TokenStream,
        order: &[&String],
    ) {
        let name = variant(kind);
        if node.is_none() {
            self.scalars
                .push(quote!(Self::#name(_) => Some(yeast::ScalarType::#name)));
        }
        let mut fields = Vec::new();
        let mut values = Vec::new();
        let mut borrowed = Vec::new();
        let mut visit = Vec::new();
        let mut list = false;
        let mut defaultable = true;
        for (key, f) in node.into_iter().flat_map(|n| &n.fields) {
            let ident = field(key);
            let card = f.cardinality;
            defaultable &= !card.required;
            let ty = if card.multiple {
                values.push(quote!(#ident: take(#key)));
                borrowed.push(quote!(#ident: n.#ident.as_deref().unwrap_or_default()));
                if input {
                    list = true;
                    quote!(L)
                } else {
                    quote!(Vec<#id>)
                }
            } else {
                values.push(quote!(#ident: take(#key).and_then(|ids| ids.into_iter().next())));
                borrowed.push(quote!(#ident: n.#ident));
                if input || !card.required {
                    quote!(Option<#id>)
                } else {
                    quote!(#id)
                }
            };
            fields.push(quote!(pub #ident: #ty));
            let ids = if card.multiple {
                quote!(&n.#ident)
            } else if input || !card.required {
                quote!(n.#ident.as_slice())
            } else {
                quote!(std::slice::from_ref(&n.#ident))
            };
            let call = if input && card.multiple {
                quote!(if let Some(ids) = &n.#ident { visit(#key, ids); })
            } else {
                quote!(if !(#ids).is_empty() { visit(#key, #ids); })
            };
            visit.push((key, call));
        }
        if input {
            visit.sort_by_key(|(key, _)| order.iter().position(|k| k == key));
        }
        let calls = visit.into_iter().map(|(_, call)| call);
        let args = list.then(|| quote!(<L>));
        self.variants.push(quote!(#name(#name #args)));
        self.kinds.push(quote!(Self::#name(_) => #kind));
        self.visits.push(quote!(Self::#name(n) => { #(#calls)* }));
        if input {
            let accessor = field(&format!("as{name}"));
            let view_args = list.then(|| quote!(<&'a [yeast::Id]>));
            self.structs.push(quote! {
                #[derive(Clone, Copy)]
                pub struct #name #args { #(#fields),* }
            });
            self.constructors
                .push(quote!(#kind => Self::#name(#name { #(#values),* })));
            self.views
                .push(quote!(Node::#name(n) => Node::#name(#name { #(#borrowed),* })));
            self.accessors.push(quote! {
                pub fn #accessor(self) -> Option<#name #view_args> {
                    if let Self::#name(n) = self { Some(n) } else { None }
                }
            });
        } else {
            let (decl, range, text) = if fields.is_empty() {
                (
                    quote!(pub struct #name(pub yeast::build::Leaf);),
                    quote!(self.0.range),
                    quote!(Some(&n.0.text)),
                )
            } else {
                (
                    quote!(pub struct #name { #(#fields),* }),
                    quote!(None),
                    quote!(None),
                )
            };
            let derive = defaultable.then(|| quote!(#[derive(Default)]));
            self.structs.push(quote! {
                #derive
                #decl
                impl yeast::build::BuildNode for #name {
                    type Output = Node;
                    fn into_node(self) -> (Node, Option<yeast::Range>) {
                        let range = #range;
                        (Node::#name(self), range)
                    }
                }
            });
            self.constructors.push(quote!(Self::#name(n) => #text));
        }
    }
    fn finish(self, input: bool, id: &TokenStream) -> TokenStream {
        let Self {
            structs,
            variants,
            kinds,
            visits,
            constructors,
            scalars,
            views,
            accessors,
        } = self;
        // Keep missing collections distinct from empty collections for raw dumps.
        // Pattern matching borrows both as slices.
        let params = input.then(|| quote!(<L = Option<Vec<yeast::Id>>>));
        let derive = input.then(|| quote!(#[derive(Clone, Copy)]));
        let (extra, methods) = if input {
            (
                quote! {
                    impl Node {
                        pub fn parse(kind: &str, mut take: impl FnMut(&str) -> Option<Vec<yeast::Id>>) -> Option<Self> {
                            Some(match kind { #(#constructors,)* _ => return None })
                        }
                    }
                    pub fn view(ast: &yeast::Ast<Node>, id: yeast::Id) -> Node<&[yeast::Id]> {
                        match &ast[id].data { #(#views),* }
                    }
                    impl<'a> Node<&'a [yeast::Id]> { #(#accessors)* }
                },
                quote!(),
            )
        } else {
            (
                quote!(),
                quote! {
                    fn text(&self) -> Option<&str> { match self { #(#constructors),* } }
                    fn scalar(&self) -> Option<yeast::ScalarType> {
                        match self { #(#scalars,)* _ => None }
                    }
                },
            )
        };
        quote! {
            #(#structs)*
            #derive
            pub enum Node #params { #(#variants),* }
            #extra
            impl yeast::Shape for Node {
                type Id = #id;
                fn kind(&self) -> &'static str { match self { #(#kinds),* } }
                fn fields<'a>(&'a self, mut visit: impl FnMut(&'static str, &'a [#id])) {
                    match self { #(#visits),* }
                }
                #methods
            }
        }
    }
}
