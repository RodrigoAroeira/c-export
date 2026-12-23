# c-export

Attribute macro that generates `#[unsafe(no_mangle)] extern "C"` wrappers and destructors from untouched, idiomatic Rust `impl` blocks.

Generated wrappers are emitted inside an anonymous `const _: () = { ... };` block so they export linker symbols without polluting your Rust namespace, rustdoc, or IDE autocomplete.

## Usage

```rust
use c_export::{c_export, export_helpers};

export_helpers!();

pub struct TextDocument {
    pub content: String,
}

#[c_export]
impl TextDocument {
    pub fn new(content: String) -> Self {
        Self { content }
    }

    pub fn push_char(&mut self, ch: char) {
        self.content.push(ch);
    }

    pub fn push_str(&mut self, s: &str) {
        self.content.push_str(s);
    }

    pub fn get_content(&self) -> String {
        self.content.clone()
    }
}
```

## Module bridge (`#[c_export::bridge]`)

Instead of placing `#[c_export]` on every `impl` block individually, annotate an inline module with `#[c_export::bridge]` to automatically export all `impl` blocks inside it:

```rust
use c_export::bridge;

#[bridge]
mod ffi {
    pub struct Accumulator {
        value: i32,
    }

    impl Accumulator {
        pub fn new(initial: i32) -> Self {
            Self { value: initial }
        }

        pub fn add(&mut self, delta: i32) {
            self.value += delta;
        }

        pub fn get(&self) -> i32 {
            self.value
        }
    }

    pub struct InternalOnly {
        pub x: i32,
    }

    #[c_export(skip)]
    impl InternalOnly {
        pub fn new(x: i32) -> Self {
            Self { x }
        }
    }
}
```

- **Inline modules only:** External declarations (`mod ffi;`) produce a compile error because proc-macros cannot inspect unloaded files.
- **Opting out:** Mark any `impl` block with `#[c_export(skip)]` to keep it Rust-only.
- **Explicit exports:** Items that already have `#[c_export]` are left untouched and won't be double-exported.

## Type mapping & ownership

- `&self` / `&mut self` → `*const T` / `*mut T`
- `self` → `*mut T` (takes ownership; do not call `*_free` afterward)
- `String` / `&str` (input) → `*const c_char` (must be valid UTF-8 and non-null)
- `char` (input) → `u32` (Unicode scalar value)
- `-> Self` → `*mut T` (free with `<type_name>_free`)
- `-> String` → `*mut c_char` (free with `c_export_free_string`)
- Private methods inside `#[c_export]` `impl` blocks are ignored.

## How it differs

`c-export` is a thin, zero-boilerplate macro for exposing existing Rust types to C without redesigning your API:

- **vs. hand-written `extern "C"`**: You keep your idiomatic `impl` block untouched and skip writing repetitive wrapper/destructor/null-check boilerplate. Generated symbols live inside `const _: () = { ... };`, so they never clutter your Rust namespace or rustdoc.
- **vs. `cbindgen`**: `cbindgen` parses `extern "C"` functions you already wrote to emit `.h` files; `c-export` generates the `extern "C"` wrappers themselves. You can actually pair `cbindgen` with `c-export` today by enabling macro expansion (`parse.expand`) in `cbindgen.toml`. (Built-in header generation is planned here too.)
- **vs. `safer-ffi`**: `safer-ffi` gives you compile-time ABI safety and header generation, at the cost of rewriting signatures around `ReprC` types and `#[ffi_export]`. Pick it when building an FFI-first library from scratch; pick `c-export` when you want to leave your Rust API alone.
- **vs. `diplomat`**: `diplomat` targets multi-language bindings (C, C++, JS, Dart, etc.) through a dedicated `#[diplomat::bridge]` module, which forces its own wrapper types (e.g. string views and write buffers) into both the Rust bridge API and the generated C headers. `c-export` lets you keep standard Rust types (`String`, `&str`, `char`, primitives) on your existing `impl` block and emits plain C types (`const char *`, `char *`, `uint32_t`, etc.) in the ABI.

## Planned features (TODO)

- [ ] Support non-opaque (`#[repr(C)]`) structs passed by value
- [ ] Expose only `pub` struct fields (keeping tuple structs opaque or requiring explicit names for `pub` numbered fields)
- [ ] Automatic C header (`.h`) generation
- [ ] Optional error-code / `Result` mapping instead of aborting on panic
