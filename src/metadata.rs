use core::mem::size_of;
use core::ptr::{NonNull, addr_of, addr_of_mut};

pub trait WithMetadataOfConst {
    fn with_metadata_of_const<U: ?Sized>(&self, ptr: *const U) -> *const U;
}

pub trait WithMetadataOfMut: WithMetadataOfConst {
    fn with_metadata_of_mut<U: ?Sized>(&self, ptr: *const U) -> *mut U;
}

impl<T: ?Sized> WithMetadataOfConst for *const T {
    #[cfg(not(feature = "nightly"))]
    fn with_metadata_of_const<U: ?Sized>(&self, ptr: *const U) -> *const U {
        if size_of::<*const U>() == size_of::<*const ()>() {
            let mut out = ptr;
            unsafe {
                core::ptr::copy_nonoverlapping(
                    addr_of!(*self) as *const u8,
                    addr_of_mut!(out) as *mut u8,
                    size_of::<*const U>(),
                )
            }
            out
        } else {
            let mut parts: [*const (); 2] = [ptr as *const (), ptr as *const ()];
            unsafe {
                core::ptr::copy_nonoverlapping(
                    addr_of!(ptr) as *const u8,
                    addr_of_mut!(parts) as *mut u8,
                    size_of::<[*const (); 2]>(),
                );
            }
            if parts[0] == (ptr as *const ()) {
                parts[0] = *self as *const ();
            } else {
                parts[1] = *self as *const ();
            }
            let mut out = ptr;
            unsafe {
                core::ptr::copy_nonoverlapping(
                    addr_of!(parts) as *const u8,
                    addr_of_mut!(out) as *mut u8,
                    size_of::<*const U>(),
                );
            }
            out
        }
    }

    #[cfg(feature = "nightly")]
    fn with_metadata_of_const<U: ?Sized>(&self, ptr: *const U) -> *const U {
        self.with_metadata_of(ptr)
    }
}

impl<T: ?Sized> WithMetadataOfConst for *mut T {
    fn with_metadata_of_const<U: ?Sized>(&self, ptr: *const U) -> *const U {
        self.with_metadata_of_mut(ptr) as *const U
    }
}

impl<T: ?Sized> WithMetadataOfMut for *mut T {
    #[cfg(not(feature = "nightly"))]
    fn with_metadata_of_mut<U: ?Sized>(&self, ptr: *const U) -> *mut U {
        (*self as *const T).with_metadata_of_const(ptr) as *mut U
    }

    #[cfg(feature = "nightly")]
    fn with_metadata_of_mut<U: ?Sized>(&self, ptr: *const U) -> *mut U {
        self.with_metadata_of(ptr)
    }
}

impl<T: ?Sized> WithMetadataOfConst for NonNull<T> {
    fn with_metadata_of_const<U: ?Sized>(&self, ptr: *const U) -> *const U {
        self.as_ptr().with_metadata_of_const(ptr)
    }
}

impl<T: ?Sized> WithMetadataOfMut for NonNull<T> {
    fn with_metadata_of_mut<U: ?Sized>(&self, ptr: *const U) -> *mut U {
        self.as_ptr().with_metadata_of_mut(ptr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thin_ptr_test() {
        let val0 = 0u32;
        let val1 = 1i32;
        let ptr0: *const u32 = &val0;
        let ptr1: *const i32 = &val1;
        let ptr2 = ptr1.with_metadata_of_const(ptr0);
        assert_eq!(ptr1.addr(), ptr2.addr());
        unsafe {
            assert_eq!(*ptr2, 1);
        }
    }

    #[test]
    fn slice_ptr_test() {
        let val0: &[u8] = &[0, 1, 2, 3, 4];
        let val1: &[u8] = &[1, 2, 3, 4, 5, 6, 7, 8];
        let ptr0: *const [u8] = val0;
        let ptr1: *const [u8] = val1;

        assert_eq!(ptr0.len(), 5);
        assert_eq!(ptr1.len(), 8);

        let ptr2 = ptr1.with_metadata_of_const(ptr0);
        assert_eq!(ptr2.len(), ptr0.len());
        assert_eq!(ptr2.addr(), ptr1.addr());
        unsafe {
            assert_eq!(&*ptr2, &val1[0..5]);
        }
    }

    #[test]
    fn trait_obj_ptr_test() {
        trait GetU32 {
            fn get_u32(&self) -> u32;
        }

        impl GetU32 for u32 {
            fn get_u32(&self) -> u32 {
                *self
            }
        }

        let val0: u32 = 42;
        let val1: u32 = 24;
        let ptr0: *const dyn GetU32 = &val0 as &dyn GetU32;
        let ptr1: *const u32 = &val1;

        unsafe {
            assert_eq!((*ptr0).get_u32(), 42);
            assert_eq!((*ptr1).get_u32(), 24);

            let ptr2 = ptr1.with_metadata_of_const(ptr0);
            assert_eq!((*ptr2).get_u32(), 24);
            assert_eq!(ptr2.addr(), ptr1.addr());
        }
    }
}
