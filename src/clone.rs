use crate::reflect::is_copy;

pub unsafe trait CloneToUninit {
    unsafe fn clone_to_uninit(&self, dest: *mut u8);
}

unsafe impl<T: Clone> CloneToUninit for T {
    unsafe fn clone_to_uninit(&self, dest: *mut u8) {
        unsafe {
            if is_copy::<T>() {
                core::ptr::copy_nonoverlapping(self, dest as *mut T, 1);
            } else {
                core::ptr::write(dest as *mut T, self.clone());
            }
        }
    }
}

unsafe impl<T: Clone> CloneToUninit for [T] {
    unsafe fn clone_to_uninit(&self, dest: *mut u8) {
        let len = self.len();
        unsafe {
            if is_copy::<T>() {
                core::ptr::copy_nonoverlapping(self.as_ptr(), dest as *mut T, len);
            } else {
                struct DropOnPanic<T> {
                    dst: *mut T,
                    count: usize,
                }

                impl<T> Drop for DropOnPanic<T> {
                    fn drop(&mut self) {
                        unsafe {
                            core::ptr::drop_in_place(core::ptr::slice_from_raw_parts_mut(
                                self.dst, self.count,
                            ));
                        }
                    }
                }

                let mut guard = DropOnPanic {
                    dst: dest as *mut T,
                    count: 0,
                };
                let src = self.as_ptr();

                while guard.count != len {
                    core::ptr::write(guard.dst.add(guard.count), (*src.add(guard.count)).clone());
                    guard.count += 1;
                }

                core::mem::forget(guard);
            }
        }
    }
}

unsafe impl CloneToUninit for str {
    unsafe fn clone_to_uninit(&self, dest: *mut u8) {
        unsafe {
            self.as_bytes().clone_to_uninit(dest);
        }
    }
}

unsafe impl CloneToUninit for core::ffi::CStr {
    unsafe fn clone_to_uninit(&self, dest: *mut u8) {
        unsafe {
            self.to_bytes_with_nul().clone_to_uninit(dest);
        }
    }
}
