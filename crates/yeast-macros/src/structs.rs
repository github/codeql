use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;
use syn::Result;
use yeast_schema::schema::Schema;

use crate::view::{field_name, fields, load, variant_name};

// A generated node can appear both on its own and as an element of an iterable.
fn translatable(ty: &TokenStream, generic: bool, extend: &TokenStream) -> TokenStream {
    let child_bound = generic.then(|| quote!(, I: yeast::Translatable<C>));
    quote! {
        impl<C: Clone #child_bound> yeast::Translatable<C> for #ty {
            fn extend_into(self, ctx: &mut yeast::build::BuildCtx<'_, C>, out: &mut Vec<yeast::OutputId>) {
                #extend
            }
        }
        impl<C: Clone #child_bound> yeast::IntoFieldId<C> for #ty {
            fn extend_into(self, ctx: &mut yeast::build::BuildCtx<'_, C>, out: &mut Vec<yeast::OutputId>) {
                yeast::Translatable::extend_into(self, ctx, out);
            }
        }
    }
}

/// Return the struct declaration, arena insertion, and child translation.
fn node_impl(
    schema: &Schema,
    kind: &str,
    name: &Ident,
    leaf: bool,
) -> Result<(TokenStream, TokenStream, TokenStream)> {
    let mut translations = Vec::new();
    let (declaration, body) = if leaf {
        (
            quote! { #[derive(Default)] pub struct #name(pub yeast::build::Leaf); },
            quote! { ctx.create_named_token_with_range(#kind, self.0.text, self.0.range) },
        )
    } else if fields(schema, kind).next().is_none() {
        (
            quote! { pub struct #name; },
            quote! { ctx.node(#kind, vec![]) },
        )
    } else {
        let mut declarations = Vec::new();
        let mut mappings = Vec::new();
        let mut insertions = Vec::new();
        let mut defaults = Vec::new();
        for (key, card) in fields(schema, kind) {
            let field = field_name(key)?;
            let (ty, mapped, ids) = if card.multiple {
                if card.required {
                    insertions.push(quote! {
                            assert!(!self.#field.is_empty(), concat!(#kind, ".", #key, " must not be empty"));
                        });
                }
                (
                    quote!(Vec<I>),
                    quote!(self.#field.into_iter().map(&mut f).collect()),
                    quote!(self.#field),
                )
            } else if card.required {
                (quote!(I), quote!(f(self.#field)), quote!(vec![self.#field]))
            } else {
                (
                    quote!(Option<I>),
                    quote!(self.#field.map(&mut f)),
                    quote!(self.#field.into_iter().collect::<Vec<_>>()),
                )
            };
            declarations.push(quote!(pub #field: #ty));
            mappings.push(quote!(#field: #mapped));
            let translate = if card.multiple {
                quote!({
                    let mut ids = Vec::new();
                    for child in self.#field {
                        yeast::Translatable::extend_into(child, ctx, &mut ids);
                    }
                    ids
                })
            } else if card.required {
                quote!(ctx.translate_one(self.#field))
            } else {
                quote!(self.#field.and_then(|child| ctx.translate_optional(child)))
            };
            translations.push(quote!(#field: #translate));
            if !card.required {
                defaults.push(quote!(#field: Default::default()));
            }
            insertions.push(quote! {
                let ids = #ids;
                if !ids.is_empty() { fields.push((#key, ids)); }
            });
        }
        let default = (defaults.len() == declarations.len()).then(|| {
            quote! {
                impl<I> Default for #name<I> {
                    fn default() -> Self { Self { #(#defaults),* } }
                }
            }
        });
        (
            quote! {
                pub struct #name<I = yeast::OutputId> { #(#declarations),* }
                impl<I> #name<I> {
                    pub fn map<J>(self, mut f: impl FnMut(I) -> J) -> #name<J> {
                        #name { #(#mappings),* }
                    }
                }
                #default
            },
            quote! { let mut fields = Vec::new(); #(#insertions)* ctx.node(#kind, fields) },
        )
    };
    let build = if translations.is_empty() {
        quote!(self)
    } else {
        quote!(#name { #(#translations),* })
    };
    Ok((declaration, body, build))
}

pub fn expand(input: TokenStream) -> Result<TokenStream> {
    let (module, path, yaml, schema) = load(input, "node_structs")?;
    let leaves = yeast_schema::node_types_yaml::leaf_kinds_from_yaml(&yaml)
        .map_err(|error| syn::Error::new(Span::call_site(), error))?;
    let mut structs = Vec::new();
    let mut variants = Vec::new();
    let mut match_arms = Vec::new();
    let generic = schema
        .concrete_named_kinds()
        .any(|kind| fields(&schema, kind).next().is_some());
    let enum_args = generic.then(|| quote!(<I>));
    let enum_params = generic.then(|| quote!(<I = yeast::OutputId>));
    for kind in schema.concrete_named_kinds() {
        let name = variant_name(kind)?;
        let has_children = fields(&schema, kind).next().is_some();
        let args = has_children.then(|| quote!(<I>));
        let ty = quote!(#name #args);
        let (declaration, body, build) = node_impl(&schema, kind, &name, leaves.contains(kind))?;
        let translate = translatable(
            &ty,
            has_children,
            &quote! {
                let node = #build;
                out.push(yeast::build::BuildNode::build(node, ctx));
            },
        );
        variants.push(quote!(#name(#ty)));
        match_arms
            .push(quote!(Self::#name(node) => yeast::Translatable::extend_into(node, ctx, out)));
        structs.push(quote! {
            #declaration
            #translate
            impl #enum_args From<#ty> for UnifiedNode #enum_args {
                fn from(node: #ty) -> Self { Self::#name(node) }
            }
            impl yeast::build::BuildNode for #name {
                fn build<C>(self, ctx: &mut yeast::build::BuildCtx<'_, C>) -> yeast::OutputId {
                    #body
                }
            }
        });
    }
    let translate_enum = translatable(
        &quote!(UnifiedNode #enum_args),
        generic,
        &quote! {
            match self { #(#match_arms),* }
        },
    );
    Ok(quote! {
        #[allow(dead_code)]
        mod #module {
            const _: &str = include_str!(#path);
            pub enum UnifiedNode #enum_params { #(#variants),* }
            #translate_enum
            #(#structs)*
        }
    })
}
