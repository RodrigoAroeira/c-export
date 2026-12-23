use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{FnArg, ImplItem, ItemImpl, PatType, ReturnType, Type, parse_macro_input};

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
    let Type::Path(type_path) = self_ty.as_ref() else {
        return syn::Error::new_spanned(self_ty, "c_export only supports named struct/enum impls")
            .to_compile_error()
            .into();
    };
    let type_ident = &type_path.path.segments.last().unwrap().ident;
    let prefix = to_snake_case(&type_ident.to_string());

    let mut wrappers = Vec::new();

    for impl_item in &input.items {
        let ImplItem::Fn(method) = impl_item else {
            continue;
        };
        if !matches!(method.vis, syn::Visibility::Public(_)) {
            continue;
        }

        let fn_name = &method.sig.ident;
        let ffi_name = format_ident!("{}_{}", prefix, fn_name);

        let mut ffi_args = Vec::new();
        let mut call_args = Vec::new();
        let mut checks = Vec::new();

        for arg in &method.sig.inputs {
            match arg {
                FnArg::Receiver(recv) => match &recv.kind {
                    syn::ReceiverKind::Reference(_, _, mutability) => {
                        checks.push(quote! {
                            assert!(!this.is_null(), "c_export: `this` pointer must not be null");
                        });
                        if mutability.is_some() {
                            ffi_args.push(quote! { this: *mut #self_ty });
                            call_args.push(quote! { unsafe { &mut *this } });
                        } else {
                            ffi_args.push(quote! { this: *const #self_ty });
                            call_args.push(quote! { unsafe { &*this } });
                        }
                    }
                    syn::ReceiverKind::Value => {
                        checks.push(quote! {
                            assert!(!this.is_null(), "c_export: `this` pointer must not be null");
                        });
                        ffi_args.push(quote! { this: *mut #self_ty });
                        call_args.push(quote! { unsafe { *Box::from_raw(this) } });
                    }
                    syn::ReceiverKind::Typed(_, ty) => {
                        return syn::Error::new_spanned(ty, "c_export does not support typed receivers like `self: Box<Self>` yet")
                            .to_compile_error()
                            .into();
                    }
                    _ => {
                        return syn::Error::new_spanned(recv, "c_export does not support this receiver kind yet")
                            .to_compile_error()
                            .into();
                    }
                }
                FnArg::Typed(PatType { pat, ty, .. }) => {
                    if is_type_ident(ty, "String") {
                        ffi_args.push(quote! { #pat: *const ::core::ffi::c_char });
                        checks.push(quote! {
                            assert!(!#pat.is_null(), "c_export: string argument must not be null");
                        });
                        call_args.push(quote! {
                            unsafe { ::std::ffi::CStr::from_ptr(#pat) }
                                .to_str()
                                .expect("invalid UTF-8")
                                .to_owned()
                        });
                    } else if is_str_ref(ty) {
                        ffi_args.push(quote! { #pat: *const ::core::ffi::c_char });
                        checks.push(quote! {
                            assert!(!#pat.is_null(), "c_export: string argument must not be null");
                        });
                        call_args.push(quote! {
                            unsafe { ::std::ffi::CStr::from_ptr(#pat) }
                                .to_str()
                                .expect("invalid UTF-8")
                        });
                    } else if is_type_ident(ty, "char") {
                        ffi_args.push(quote! { #pat: u32 });
                        call_args.push(quote! {
                            ::core::char::from_u32(#pat).expect("invalid Unicode scalar value")
                        });
                    } else {
                        ffi_args.push(quote! { #pat: #ty });
                        call_args.push(quote! { #pat });
                    }
                }
            }
        }

        let call_expr = quote! { #type_ident::#fn_name(#(#call_args),*) };

        let (ffi_ret, doc_comment, body) = match &method.sig.output {
            ReturnType::Default => (quote! {}, quote! {}, quote! { #call_expr; }),
            ReturnType::Type(_, ty)
                if is_type_ident(ty, "Self") || is_type_ident(ty, &type_ident.to_string()) =>
            {
                let doc = format!(
                    "Caller owns the returned pointer and must free it with `{prefix}_free`."
                );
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
        };

        wrappers.push(quote! {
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
        });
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
