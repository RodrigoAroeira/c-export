use std::ffi::{CStr, CString, c_char};

use c_export::{c_export, export_helpers};

export_helpers!();

pub struct Counter {
    value: i32,
}

#[c_export]
impl Counter {
    pub fn new(initial: i32) -> Self {
        Self { value: initial }
    }

    pub fn add(&mut self, delta: i32) {
        self.value += delta;
    }

    pub fn get(&self) -> i32 {
        self.value
    }

    pub fn into_value(self) -> i32 {
        self.value
    }

    #[allow(dead_code)]
    fn private_helper(&self) -> i32 {
        self.value * 2
    }
}

pub struct Label {
    text: String,
}

#[c_export]
impl Label {
    pub fn from_str_ref(s: &str) -> Self {
        Self {
            text: s.to_owned(),
        }
    }

    pub fn replace(&mut self, s: &str) {
        self.text = s.to_owned();
    }

    pub fn append_owned(&mut self, s: String) {
        self.text.push_str(&s);
    }

    pub fn append_char(&mut self, ch: char) {
        self.text.push(ch);
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn to_string_copy(&self) -> String {
        self.text.clone()
    }
}

#[allow(improper_ctypes)]
unsafe extern "C" {
    fn counter_new(initial: i32) -> *mut Counter;
    fn counter_add(this: *mut Counter, delta: i32);
    fn counter_get(this: *const Counter) -> i32;
    fn counter_into_value(this: *mut Counter) -> i32;
    fn counter_free(this: *mut Counter);

    fn label_from_str_ref(s: *const c_char) -> *mut Label;
    fn label_replace(this: *mut Label, s: *const c_char);
    fn label_append_owned(this: *mut Label, s: *const c_char);
    fn label_append_char(this: *mut Label, ch: u32);
    fn label_is_empty(this: *const Label) -> bool;
    fn label_to_string_copy(this: *const Label) -> *mut c_char;
    fn label_free(this: *mut Label);
}

#[test]
fn counter_lifecycle_and_consuming_self() {
    let c = unsafe { counter_new(10) };
    assert!(!c.is_null());

    unsafe { counter_add(c, -3) };
    assert_eq!(unsafe { counter_get(c) }, 7);

    // Consuming receiver takes ownership; do not call counter_free after this.
    let final_val = unsafe { counter_into_value(c) };
    assert_eq!(final_val, 7);
}

#[test]
fn counter_free_null_is_safe() {
    unsafe { counter_free(std::ptr::null_mut()) };
}

#[test]
fn label_str_string_char_and_utf8() {
    let empty = CString::new("").unwrap();
    let label = unsafe { label_from_str_ref(empty.as_ptr()) };
    assert!(!label.is_null());
    assert!(unsafe { label_is_empty(label) });

    let hello = CString::new("olá").unwrap();
    unsafe { label_replace(label, hello.as_ptr()) };
    assert!(!unsafe { label_is_empty(label) });

    let suffix = CString::new(" mundo").unwrap();
    unsafe {
        label_append_owned(label, suffix.as_ptr());
        label_append_char(label, '🚀' as u32);
    }

    let out_ptr = unsafe { label_to_string_copy(label) };
    assert!(!out_ptr.is_null());
    let out = unsafe { CStr::from_ptr(out_ptr) }.to_str().unwrap();
    assert_eq!(out, "olá mundo🚀");

    c_export_free_string(out_ptr);
    unsafe { label_free(label) };
}

#[test]
fn free_string_null_is_safe() {
    c_export_free_string(std::ptr::null_mut());
}
