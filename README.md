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

## Type mapping & ownership

- `&self` / `&mut self` → `*const T` / `*mut T`
- `self` → `*mut T` (takes ownership; do not call `*_free` afterward)
- `String` / `&str` (input) → `*const c_char` (must be valid UTF-8 and non-null)
- `char` (input) → `u32` (Unicode scalar value)
- `-> Self` → `*mut T` (free with `<type_name>_free`)
- `-> String` → `*mut c_char` (free with `c_export_free_string`)
- Private methods inside `#[c_export]` `impl` blocks are ignored.
