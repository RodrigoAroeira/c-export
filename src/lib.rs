use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{
    Attribute, FnArg, ImplItem, ImplItemFn, Item, ItemImpl, ItemMod, PatType, ReturnType, Type,
    parse_macro_input, parse_quote,
};

fn to_snake_case(s: &str) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if ch.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn is_type_ident(ty: &Type, target: &str) -> bool {
    matches!(ty, Type::Path(tp) if tp.path.segments.last().is_some_and(|s| s.ident == target))
}

fn is_str_ref(ty: &Type) -> bool {
    matches!(ty, Type::Reference(r) if r.mutability.is_none() && is_type_ident(&r.elem, "str"))
}

fn extract_type_ident(self_ty: &Type) -> syn::Result<&syn::Ident> {
    let Type::Path(type_path) = self_ty else {
        return Err(syn::Error::new_spanned(
            self_ty,
            "c_export only supports named struct/enum impls",
        ));
    };
    Ok(&type_path.path.segments.last().unwrap().ident)
}

struct MappedArg {
    ffi_arg: TokenStream2,
    call_arg: TokenStream2,
    check: Option<TokenStream2>,
}

fn map_arg(arg: &FnArg, self_ty: &Type) -> syn::Result<MappedArg> {
    match arg {
        FnArg::Receiver(recv) => match &recv.kind {
            syn::ReceiverKind::Reference(_, _, mutability) => {
                let check = Some(quote! {
                    assert!(!this.is_null(), "c_export: `this` pointer must not be null");
                });
                if mutability.is_some() {
                    Ok(MappedArg {
                        ffi_arg: quote! { this: *mut #self_ty },
                        call_arg: quote! { unsafe { &mut *this } },
                        check,
                    })
                } else {
                    Ok(MappedArg {
                        ffi_arg: quote! { this: *const #self_ty },
                        call_arg: quote! { unsafe { &*this } },
                        check,
                    })
                }
            }
            syn::ReceiverKind::Value => Ok(MappedArg {
                ffi_arg: quote! { this: *mut #self_ty },
                call_arg: quote! { unsafe { *Box::from_raw(this) } },
                check: Some(quote! {
                    assert!(!this.is_null(), "c_export: `this` pointer must not be null");
                }),
            }),
            syn::ReceiverKind::Typed(_, ty) => Err(syn::Error::new_spanned(
                ty,
                "c_export does not support typed receivers like `self: Box<Self>` yet",
            )),
            _ => Err(syn::Error::new_spanned(
                recv,
                "c_export does not support this receiver kind yet",
            )),
        },
        FnArg::Typed(PatType { pat, ty, .. }) => {
            if is_type_ident(ty, "String") {
                Ok(MappedArg {
                    ffi_arg: quote! { #pat: *const ::core::ffi::c_char },
                    call_arg: quote! {
                        unsafe { ::std::ffi::CStr::from_ptr(#pat) }
                            .to_str()
                            .expect("invalid UTF-8")
                            .to_owned()
                    },
                    check: Some(quote! {
                        assert!(!#pat.is_null(), "c_export: string argument must not be null");
                    }),
                })
            } else if is_str_ref(ty) {
                Ok(MappedArg {
                    ffi_arg: quote! { #pat: *const ::core::ffi::c_char },
                    call_arg: quote! {
                        unsafe { ::std::ffi::CStr::from_ptr(#pat) }
                            .to_str()
                            .expect("invalid UTF-8")
                    },
                    check: Some(quote! {
                        assert!(!#pat.is_null(), "c_export: string argument must not be null");
                    }),
                })
            } else if is_type_ident(ty, "char") {
                Ok(MappedArg {
                    ffi_arg: quote! { #pat: u32 },
                    call_arg: quote! {
                        ::core::char::from_u32(#pat).expect("invalid Unicode scalar value")
                    },
                    check: None,
                })
            } else {
                Ok(MappedArg {
                    ffi_arg: quote! { #pat: #ty },
                    call_arg: quote! { #pat },
                    check: None,
                })
            }
        }
    }
}

fn map_return(
    output: &ReturnType,
    call_expr: TokenStream2,
    self_ty: &Type,
    type_name: &str,
    prefix: &str,
) -> (TokenStream2, TokenStream2, TokenStream2) {
    match output {
        ReturnType::Default => (quote! {}, quote! {}, quote! { #call_expr; }),
        ReturnType::Type(_, ty) if is_type_ident(ty, "Self") || is_type_ident(ty, type_name) => {
            let doc =
                format!("Caller owns the returned pointer and must free it with `{prefix}_free`.");
            (
                quote! { -> *mut #self_ty },
                quote! { #[doc = #doc] },
                quote! { Box::into_raw(Box::new(#call_expr)) },
            )
        }
        ReturnType::Type(_, ty) if is_type_ident(ty, "String") => (
            quote! { -> *mut ::core::ffi::c_char },
            quote! {
                /// Caller owns the returned string and must free it with `c_export_free_string`.
            },
            quote! {
                ::std::ffi::CString::new(#call_expr)
                    .expect("interior null byte")
                    .into_raw()
            },
        ),
        ReturnType::Type(_, ty) => (quote! { -> #ty }, quote! {}, call_expr),
    }
}

fn build_method_wrapper(
    method: &ImplItemFn,
    self_ty: &Type,
    type_ident: &syn::Ident,
    prefix: &str,
) -> syn::Result<TokenStream2> {
    let fn_name = &method.sig.ident;
    let ffi_name = format_ident!("{}_{}", prefix, fn_name);

    let mut ffi_args = Vec::new();
    let mut call_args = Vec::new();
    let mut checks = Vec::new();

    for arg in &method.sig.inputs {
        let mapped = map_arg(arg, self_ty)?;
        ffi_args.push(mapped.ffi_arg);
        call_args.push(mapped.call_arg);
        if let Some(check) = mapped.check {
            checks.push(check);
        }
    }

    let call_expr = quote! { #type_ident::#fn_name(#(#call_args),*) };
    let (ffi_ret, doc_comment, body) = map_return(
        &method.sig.output,
        call_expr,
        self_ty,
        &type_ident.to_string(),
        prefix,
    );

    Ok(quote! {
        #doc_comment
        #[unsafe(no_mangle)]
        pub extern "C" fn #ffi_name(#(#ffi_args),*) #ffi_ret {
            match ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| {
                #(#checks)*
                #body
            })) {
                Ok(val) => val,
                Err(_) => ::std::process::abort(),
            }
        }
    })
}

fn is_c_export_attr(attr: &Attribute) -> bool {
    attr.path()
        .segments
        .last()
        .is_some_and(|s| s.ident == "c_export")
}

fn has_skip_attr(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if !is_c_export_attr(attr) {
            return false;
        }
        let syn::Meta::List(list) = &attr.meta else {
            return false;
        };
        list.tokens.to_string().trim() == "skip"
    })
}

fn has_c_export_attr(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        is_c_export_attr(attr)
            && !matches!(&attr.meta, syn::Meta::List(list) if list.tokens.to_string().trim() == "skip")
    })
}

#[proc_macro]
pub fn export_helpers(_input: TokenStream) -> TokenStream {
    quote! {
        /// Frees a heap-allocated C string previously returned by a `c_export` function.
        /// Passing a null pointer is a safe no-op.
        #[unsafe(no_mangle)]
        pub extern "C" fn c_export_free_string(ptr: *mut ::core::ffi::c_char) {
            if !ptr.is_null() {
                unsafe { drop(::std::ffi::CString::from_raw(ptr)) };
            }
        }
    }
    .into()
}

#[proc_macro_attribute]
pub fn c_export(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as ItemImpl);

    let self_ty = &input.self_ty;
    let type_ident = match extract_type_ident(self_ty) {
        Ok(ident) => ident,
        Err(err) => return err.to_compile_error().into(),
    };
    let prefix = to_snake_case(&type_ident.to_string());

    let mut wrappers = Vec::new();

    for impl_item in &input.items {
        let ImplItem::Fn(method) = impl_item else {
            continue;
        };
        if !matches!(method.vis, syn::Visibility::Public(_)) {
            continue;
        }
        match build_method_wrapper(method, self_ty, type_ident, &prefix) {
            Ok(wrapper) => wrappers.push(wrapper),
            Err(err) => return err.to_compile_error().into(),
        }
    }

    let free_fn_name = format_ident!("{}_free", prefix);
    let expanded = quote! {
        #input

        const _: () = {

            #(#wrappers)*

            /// Frees a pointer returned by this type's constructor.
            /// Passing a null pointer is a safe no-op.
            #[unsafe(no_mangle)]
            pub extern "C" fn #free_fn_name(this: *mut #self_ty) {
                if !this.is_null() {
                    unsafe { drop(Box::from_raw(this)) };
                }
            }
        };
    };

    expanded.into()
}

#[proc_macro_attribute]
pub fn bridge(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut input = parse_macro_input!(item as ItemMod);

    let Some((_, items)) = &mut input.content else {
        return syn::Error::new_spanned(
            &input,
            "c_export::bridge only supports inline modules (`mod foo { ... }`)",
        )
        .to_compile_error()
        .into();
    };

    for item in items.iter_mut() {
        let Item::Impl(item_impl) = item else {
            continue;
        };
        if has_skip_attr(&item_impl.attrs) {
            item_impl.attrs.retain(|attr| !is_c_export_attr(attr));
            continue;
        }
        if !has_c_export_attr(&item_impl.attrs) {
            item_impl.attrs.push(parse_quote!(#[::c_export::c_export]));
        }
    }

    quote!(#input).into()
}
