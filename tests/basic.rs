use std::ffi::{CStr, CString, c_char};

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

#[allow(improper_ctypes)]
unsafe extern "C" {
    fn text_document_new(content: *const c_char) -> *mut TextDocument;
    fn text_document_push_char(this: *mut TextDocument, ch: u32);
    fn text_document_push_str(this: *mut TextDocument, s: *const c_char);
    fn text_document_get_content(this: *const TextDocument) -> *mut c_char;
    fn text_document_free(this: *mut TextDocument);
}

#[test]
fn round_trip_text_document() {
    let initial = CString::new("hi").unwrap();
    let suffix = CString::new(" world").unwrap();
    let doc = unsafe { text_document_new(initial.as_ptr()) };
    assert!(!doc.is_null());

    unsafe {
        text_document_push_char(doc, '!' as u32);
        text_document_push_str(doc, suffix.as_ptr());
        text_document_push_char(doc, '🦀' as u32);
    }

    let out_ptr = unsafe { text_document_get_content(doc) };
    assert!(!out_ptr.is_null());
    let out = unsafe { CStr::from_ptr(out_ptr) }.to_str().unwrap();
    assert_eq!(out, "hi! world🦀");

    c_export_free_string(out_ptr);
    unsafe { text_document_free(doc) };
}
