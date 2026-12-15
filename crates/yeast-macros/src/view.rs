use std::fs;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Ident, Result};
use yeast_schema::{CHILD_FIELD, node_types_yaml};

use crate::parse::parse_schema_declaration;

pub(super) fn variant_name(name: &str) -> Result<Ident> {
    let mut name_out = String::new();
    for word in name.split('_').filter(|w| !w.is_empty()) {
        let mut chars = word.chars();
        name_out.extend(chars.next().unwrap().to_uppercase());
        name_out.extend(chars);
    }
    syn::parse_str(&name_out)
}

pub(super) fn field_name(name: &str) -> Result<Ident> {
    let mut snake = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() && !snake.is_empty() {
            snake.push('_');
        }
        snake.push(c.to_ascii_lowercase());
    }
    syn::parse_str(&snake).or_else(|_| syn::parse_str(&format!("r#{snake}")))
}

pub(super) fn load(
    input: TokenStream,
    macro_name: &str,
) -> Result<(Ident, syn::LitStr, String, yeast_schema::schema::Schema)> {
    let (module, path) = parse_schema_declaration(input, macro_name, "schema")?;
    let schema_path = path.value();
    let yaml = fs::read_to_string(&schema_path)
        .map_err(|e| syn::Error::new(Span::call_site(), format!("{schema_path}: {e}")))?;
    let schema = node_types_yaml::schema_from_yaml(&yaml)
        .map_err(|e| syn::Error::new(Span::call_site(), e))?;
    Ok((module, path, yaml, schema))
}

pub(super) fn fields<'a>(
    schema: &'a yeast_schema::schema::Schema,
    kind: &'a str,
) -> impl Iterator<Item = (&'static str, yeast_schema::schema::FieldCardinality)> + 'a {
    schema
        .field_order(kind)
        .into_iter()
        .flatten()
        .copied()
        .filter(|&id| id != CHILD_FIELD)
        .chain([CHILD_FIELD])
        .filter_map(move |id| {
            Some((
                schema.field_name_for_id(id)?,
                schema.field_cardinality(kind, id)?,
            ))
        })
}

pub fn expand(input: TokenStream) -> Result<TokenStream> {
    let (module, path, _, schema) = load(input, "node_views")?;

    let mut structs = Vec::new();
    let mut variants = Vec::new();
    let mut accessors = Vec::new();
    let mut arms = Vec::new();
    let mut map_arms = Vec::new();
    let (mut has_single, mut has_list) = (false, false);
    for kind in schema.concrete_named_kinds() {
        let variant = variant_name(kind)?;
        let mut fields = Vec::new();
        let mut values = Vec::new();
        let mut mapped = Vec::new();
        let (mut single, mut list) = (false, false);
        for (name, card) in self::fields(&schema, kind) {
            let field = field_name(name)?;
            if card.multiple {
                list = true;
                fields.push(quote! { pub #field: L });
                values.push(quote! { #field: children(#name) });
                mapped.push(quote! { #field: node.#field.iter().copied().map(&mut f).collect() });
            } else {
                single = true;
                fields.push(quote! { pub #field: Option<C> });
                mapped.push(quote! { #field: node.#field.map(&mut f) });
                values.push(quote! { #field: match children(#name) {
                    [] => None,
                    [id] => Some(*id),
                    _ => return Node::Other(node),
                } });
            }
        }
        let (params, borrowed) = match (single, list) {
            (true, true) => (quote!(<C, L>), quote!(<I, &'a [I]>)),
            (true, false) => (quote!(<C>), quote!(<I>)),
            (false, true) => (quote!(<L>), quote!(<&'a [I]>)),
            (false, false) => (quote!(), quote!()),
        };
        has_single |= single;
        has_list |= list;
        if fields.is_empty() {
            map_arms.push(quote!(Self::#variant(node) => Node::#variant(node)));
        } else {
            map_arms
                .push(quote!(Self::#variant(node) => Node::#variant(#variant { #(#mapped),* })));
        }
        let (declaration, value) = if fields.is_empty() {
            (quote!(pub struct #variant;), quote!(#variant))
        } else {
            (
                quote!(pub struct #variant #params { #(#fields),* }),
                quote!(#variant { #(#values),* }),
            )
        };
        structs.push(quote!(#[derive(Clone, Copy)] #declaration));
        variants.push(quote!(#variant(#variant #params)));
        let accessor = field_name(&format!("as{variant}"))?;
        accessors.push(quote! {
            pub fn #accessor(&self) -> Option<#variant #borrowed> {
                match self { Self::#variant(node) => Some(*node), _ => None }
            }
        });
        arms.push(quote!(#kind => Node::#variant(#value)));
    }
    let child_param = has_single.then(|| quote!(, C = I));
    let list_param = has_list.then(|| quote!(, L = &'a [I]));
    let mapped_child = has_single.then(|| quote!(, T));
    let mapped_list = has_list.then(|| quote!(, Vec<T>));
    Ok(quote! {
        #[allow(dead_code)]
        mod #module {
            const _: &str = include_str!(#path);
            #(#structs)*
            #[derive(Clone, Copy)]
            pub enum Node<'a, I: yeast::TreeId #child_param #list_param> {
                #(#variants,)*
                Other(&'a yeast::Node<I>),
            }
            impl<'a, I: yeast::TreeId> Node<'a, I> {
                #(#accessors)*

                pub fn map<T>(self, mut f: impl FnMut(I) -> T) -> Node<'a, I #mapped_child #mapped_list> {
                    match self {
                        #(#map_arms,)*
                        Self::Other(node) => Node::Other(node),
                    }
                }
            }

            pub fn view<I: yeast::TreeId>(ast: &yeast::Ast<I>, id: I) -> Node<'_, I> {
                let node = ast.get_node(id).expect("node ID must belong to this arena");
                if !node.is_named() { return Node::Other(node); }
                let children = |name| ast.field_id_for_name(name)
                    .map_or(&[][..], |field| node.field_children(field));
                match node.kind_name() {
                    #(#arms,)*
                    _ => Node::Other(node),
                }
            }
        }
    })
}
