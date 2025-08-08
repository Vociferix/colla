use core::mem::size_of;
use core::ptr::NonNull;

pub trait WithMetadataOf {
    fn with_metadata_of<U: ?Sized>(&self, ptr: *const U) -> *const U;
}

pub trait WithMetadataOfMut: WithMetadataOf {
    fn with_metadata_of_mut<U: ?Sized>(&self, ptr: *const U) -> *mut U;
}

impl<T: ?Sized> WithMetadataOf for *const T {
    #[cfg(not(feature = "nightly"))]
    fn with_metadata_of<U: ?Sized>(&self, ptr: *const U) -> *const U {
        unsafe {
            const THIN_PTR_SIZE: usize = core::mem::size_of::<*const u8>();
            let mut out = ptr;
            if const { size_of::<*const U>() == THIN_PTR_SIZE } {
                core::ptr::copy_nonoverlapping(
                    self as *const Self as *const u8,
                    core::ptr::addr_of_mut!(out) as *mut u8,
                    THIN_PTR_SIZE,
                );
            } else {
                let addr = out.addr().to_ne_bytes();
                let bytes = {
                    let ptr = core::ptr::addr_of_mut!(out) as *mut u8;
                    core::slice::from_raw_parts_mut(ptr, size_of::<*const U>())
                };
                let src = self.addr().to_ne_bytes();
                if addr == bytes[..size_of::<usize>()] {
                    core::ptr::copy_nonoverlapping(
                        src.as_ptr(),
                        bytes.as_mut_ptr(),
                        size_of::<usize>(),
                    );
                } else {
                    core::ptr::copy_nonoverlapping(
                        src.as_ptr(),
                        bytes
                            .as_mut_ptr()
                            .add(size_of::<*const U>() - size_of::<usize>()),
                        size_of::<usize>(),
                    );
                }
            }
            out
        }
    }

    #[cfg(feature = "nightly")]
    fn with_metadata_of<U: ?Sized>(&self, ptr: *const U) -> *const U {
        self.with_metadata_of(ptr)
    }
}

impl<T: ?Sized> WithMetadataOf for *mut T {
    fn with_metadata_of<U: ?Sized>(&self, ptr: *const U) -> *const U {
        self.with_metadata_of_mut(ptr) as *const U
    }
}

impl<T: ?Sized> WithMetadataOfMut for *mut T {
    #[cfg(not(feature = "nightly"))]
    fn with_metadata_of_mut<U: ?Sized>(&self, ptr: *const U) -> *mut U {
        WithMetadataOf::with_metadata_of(&(*self as *const T), ptr) as *mut U
    }

    #[cfg(feature = "nightly")]
    fn with_metadata_of_mut<U: ?Sized>(&self, ptr: *const U) -> *mut U {
        self.with_metadata_of(ptr)
    }
}

impl<T: ?Sized> WithMetadataOf for NonNull<T> {
    fn with_metadata_of<U: ?Sized>(&self, ptr: *const U) -> *const U {
        WithMetadataOf::with_metadata_of(&self.as_ptr(), ptr)
    }
}

impl<T: ?Sized> WithMetadataOfMut for NonNull<T> {
    fn with_metadata_of_mut<U: ?Sized>(&self, ptr: *const U) -> *mut U {
        self.as_ptr().with_metadata_of_mut(ptr)
    }
}
