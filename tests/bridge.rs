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

use ffi::*;

#[allow(improper_ctypes)]
unsafe extern "C" {
    fn accumulator_new(initial: i32) -> *mut ffi::Accumulator;
    fn accumulator_add(this: *mut ffi::Accumulator, delta: i32);
    fn accumulator_get(this: *const ffi::Accumulator) -> i32;
    fn accumulator_free(this: *mut ffi::Accumulator);
}

#[test]
fn bridge_exports_impl_and_skips_marked_impl() {
    let acc = unsafe { accumulator_new(10) };
    assert!(!acc.is_null());

    unsafe {
        accumulator_add(acc, 5);
        assert_eq!(accumulator_get(acc), 15);
        accumulator_free(acc);
    }

    // InternalOnly is usable in Rust without generating any C symbols.
    let internal = InternalOnly::new(42);
    assert_eq!(internal.x, 42);
}
