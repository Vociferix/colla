use crate::alloc::{AllocError, Allocator, Layout};
use crate::alloc_error;
use crate::convert::{FromIn, IntoIn};
use crate::iter::FromIteratorIn;
use crate::string::String;
use crate::vec::Vec;
use core::any::Any;
use core::mem::{ManuallyDrop, MaybeUninit, size_of};
use core::pin::Pin;
use core::ptr::NonNull;

pub struct Box<
    T: ?Sized,
    #[cfg(not(feature = "alloc"))] A: Allocator,
    #[cfg(feature = "alloc")] A: Allocator = crate::alloc::Global,
> {
    ptr: NonNull<T>,
    alloc: A,
}

impl<A: Allocator> Box<dyn Any, A> {
    pub fn downcast<T: Any>(self) -> Result<Box<T, A>, Self> {
        if self.is::<T>() {
            unsafe { Ok(self.downcast_unchecked::<T>()) }
        } else {
            Err(self)
        }
    }

    pub unsafe fn downcast_unchecked<T: Any>(self) -> Box<T, A> {
        debug_assert!(self.is::<T>());
        unsafe {
            let (raw, alloc) = Box::into_raw_with_allocator(self);
            Box::from_raw_in(raw as *mut T, alloc)
        }
    }
}

impl<A: Allocator> Box<dyn Any + Send, A> {
    pub fn downcast<T: Any + Send>(self) -> Result<Box<T, A>, Self> {
        if self.is::<T>() {
            unsafe { Ok(self.downcast_unchecked::<T>()) }
        } else {
            Err(self)
        }
    }

    pub unsafe fn downcast_unchecked<T: Any + Send>(self) -> Box<T, A> {
        debug_assert!(self.is::<T>());
        unsafe {
            let (raw, alloc) = Box::into_raw_with_allocator(self);
            Box::from_raw_in(raw as *mut T, alloc)
        }
    }
}

impl<A: Allocator> Box<dyn Any + Send + Sync, A> {
    pub fn downcast<T: Any + Send + Sync>(self) -> Result<Box<T, A>, Self> {
        if self.is::<T>() {
            unsafe { Ok(self.downcast_unchecked::<T>()) }
        } else {
            Err(self)
        }
    }

    pub unsafe fn downcast_unchecked<T: Any + Send + Sync>(self) -> Box<T, A> {
        debug_assert!(self.is::<T>());
        unsafe {
            let (raw, alloc) = Box::into_raw_with_allocator(self);
            Box::from_raw_in(raw as *mut T, alloc)
        }
    }
}

impl<T, A: Allocator + Default> Box<T, A> {
    pub fn new(x: T) -> Self {
        Self::new_in(x, A::default())
    }

    pub fn try_new(x: T) -> Result<Self, AllocError> {
        Self::try_new_in(x, A::default())
    }

    pub fn pin(x: T) -> Pin<Self> {
        Self::pin_in(x, A::default())
    }

    pub fn try_pin(x: T) -> Result<Pin<Self>, AllocError> {
        Self::try_pin_in(x, A::default())
    }

    pub fn new_uninit() -> Box<MaybeUninit<T>, A> {
        Self::new_uninit_in(A::default())
    }

    pub fn try_new_uninit() -> Result<Box<MaybeUninit<T>, A>, AllocError> {
        Self::try_new_uninit_in(A::default())
    }

    pub fn new_zeroed() -> Box<MaybeUninit<T>, A> {
        Self::new_zeroed_in(A::default())
    }

    pub fn try_new_zeroed() -> Result<Box<MaybeUninit<T>, A>, AllocError> {
        Self::try_new_zeroed_in(A::default())
    }
}

impl<T, A: Allocator> Box<T, A> {
    pub fn new_in(x: T, alloc: A) -> Self {
        match Self::try_new_in(x, alloc) {
            Ok(boxed) => boxed,
            Err(_) => alloc_error(Layout::new::<MaybeUninit<T>>()),
        }
    }

    pub fn try_new_in(x: T, alloc: A) -> Result<Self, AllocError> {
        Ok(Box::write(Self::try_new_uninit_in(alloc)?, x))
    }

    pub fn new_uninit_in(alloc: A) -> Box<MaybeUninit<T>, A> {
        match Self::try_new_uninit_in(alloc) {
            Ok(boxed) => boxed,
            Err(_) => alloc_error(Layout::new::<MaybeUninit<T>>()),
        }
    }

    pub fn try_new_uninit_in(alloc: A) -> Result<Box<MaybeUninit<T>, A>, AllocError> {
        let ptr = if size_of::<MaybeUninit<T>>() == 0 {
            NonNull::dangling()
        } else {
            alloc.allocate(Layout::new::<T>())?.cast()
        };
        Ok(Box { ptr, alloc })
    }

    pub fn new_zeroed_in(alloc: A) -> Box<MaybeUninit<T>, A> {
        match Self::try_new_zeroed_in(alloc) {
            Ok(boxed) => boxed,
            Err(_) => alloc_error(Layout::new::<MaybeUninit<T>>()),
        }
    }

    pub fn try_new_zeroed_in(alloc: A) -> Result<Box<MaybeUninit<T>, A>, AllocError> {
        let ptr = if size_of::<MaybeUninit<T>>() == 0 {
            NonNull::dangling()
        } else {
            alloc.allocate_zeroed(Layout::new::<T>())?.cast()
        };
        Ok(Box { ptr, alloc })
    }

    pub fn pin_in(x: T, alloc: A) -> Pin<Self> {
        Self::into_pin(Self::new_in(x, alloc))
    }

    pub fn try_pin_in(x: T, alloc: A) -> Result<Pin<Self>, AllocError> {
        Self::try_new_in(x, alloc).map(Self::into_pin)
    }

    pub fn into_boxed_slice(boxed: Self) -> Box<[T], A> {
        let (raw, alloc) = Box::into_raw_with_allocator(boxed);
        unsafe { Box::from_raw_in(raw as *mut [T; 1], alloc) }
    }

    pub fn into_inner(boxed: Self) -> T {
        let (raw, alloc) = Box::into_raw_with_allocator(boxed);
        let boxed: Box<ManuallyDrop<T>, A> = unsafe { Box::from_raw_in(raw.cast(), alloc) };
        unsafe { core::ptr::read(boxed.ptr.as_ptr().cast()) }
    }
}

impl<T, A: Allocator + Default> Box<[T], A> {
    pub fn new_uninit_slice(len: usize) -> Box<[MaybeUninit<T>], A> {
        Self::new_uninit_slice_in(len, A::default())
    }

    pub fn try_new_uninit_slice(len: usize) -> Result<Box<[MaybeUninit<T>], A>, AllocError> {
        Self::try_new_uninit_slice_in(len, A::default())
    }

    pub fn new_zeroed_slice(len: usize) -> Box<[MaybeUninit<T>], A> {
        Self::new_zeroed_slice_in(len, A::default())
    }

    pub fn try_new_zeroed_slice(len: usize) -> Result<Box<[MaybeUninit<T>], A>, AllocError> {
        Self::try_new_zeroed_slice_in(len, A::default())
    }
}

enum SliceAllocError {
    CapOverflow,
    AllocError(Layout),
}

impl<T, A: Allocator> Box<[T], A> {
    fn alloc_slice<F>(len: usize, alloc: F) -> Result<NonNull<[MaybeUninit<T>]>, SliceAllocError>
    where
        F: FnOnce(Layout) -> Result<NonNull<[u8]>, AllocError>,
    {
        if size_of::<T>() == 0 || len == 0 {
            let ptr: NonNull<MaybeUninit<T>> = NonNull::dangling();
            unsafe {
                Ok(NonNull::new_unchecked(core::ptr::slice_from_raw_parts_mut(
                    ptr.as_ptr(),
                    len,
                )))
            }
        } else {
            let layout = match Layout::array::<MaybeUninit<T>>(len) {
                Ok(layout) => layout,
                Err(_) => {
                    return Err(SliceAllocError::CapOverflow);
                }
            };
            if usize::BITS < 64 && layout.size() > (isize::MAX as usize) {
                return Err(SliceAllocError::CapOverflow);
            }

            let mem = match alloc(layout) {
                Ok(mem) => mem,
                Err(_) => {
                    return Err(SliceAllocError::AllocError(layout));
                }
            };
            unsafe {
                Ok(NonNull::new_unchecked(core::ptr::slice_from_raw_parts_mut(
                    mem.cast().as_ptr(),
                    len,
                )))
            }
        }
    }

    pub fn new_uninit_slice_in(len: usize, alloc: A) -> Box<[MaybeUninit<T>], A> {
        let ptr = match Self::alloc_slice(len, |layout| alloc.allocate(layout)) {
            Ok(ptr) => ptr,
            Err(SliceAllocError::CapOverflow) => panic!("capacity overflow"),
            Err(SliceAllocError::AllocError(layout)) => alloc_error(layout),
        };
        Box { ptr, alloc }
    }

    pub fn try_new_uninit_slice_in(
        len: usize,
        alloc: A,
    ) -> Result<Box<[MaybeUninit<T>], A>, AllocError> {
        let ptr = match Self::alloc_slice(len, |layout| alloc.allocate(layout)) {
            Ok(ptr) => ptr,
            Err(_) => {
                return Err(AllocError);
            }
        };
        Ok(Box { ptr, alloc })
    }

    pub fn new_zeroed_slice_in(len: usize, alloc: A) -> Box<[MaybeUninit<T>], A> {
        let ptr = match Self::alloc_slice(len, |layout| alloc.allocate_zeroed(layout)) {
            Ok(ptr) => ptr,
            Err(SliceAllocError::CapOverflow) => panic!("capacity overflow"),
            Err(SliceAllocError::AllocError(layout)) => alloc_error(layout),
        };
        Box { ptr, alloc }
    }

    pub fn try_new_zeroed_slice_in(
        len: usize,
        alloc: A,
    ) -> Result<Box<[MaybeUninit<T>], A>, AllocError> {
        let ptr = match Self::alloc_slice(len, |layout| alloc.allocate_zeroed(layout)) {
            Ok(ptr) => ptr,
            Err(_) => {
                return Err(AllocError);
            }
        };
        Ok(Box { ptr, alloc })
    }

    pub fn into_array<const N: usize>(self) -> Option<Box<[T; N], A>> {
        if self.len() == N {
            let (raw, alloc) = Self::into_raw_with_allocator(self);
            Some(unsafe { Box::from_raw_in(raw as *mut [T; N], alloc) })
        } else {
            None
        }
    }
}

impl<T, A: Allocator> Box<MaybeUninit<T>, A> {
    pub unsafe fn assume_init(self) -> Box<T, A> {
        let (raw, alloc) = Self::into_non_null_with_allocator(self);
        unsafe { Box::from_non_null_in(raw.cast(), alloc) }
    }

    pub fn write(mut boxed: Self, value: T) -> Box<T, A> {
        unsafe {
            (*boxed).write(value);
            boxed.assume_init()
        }
    }
}

impl<T, A: Allocator> Box<[MaybeUninit<T>], A> {
    pub unsafe fn assume_init(self) -> Box<[T], A> {
        let (raw, alloc) = Box::into_raw_with_allocator(self);
        unsafe { Box::from_raw_in(raw as *mut [T], alloc) }
    }
}

impl<T: ?Sized, A: Allocator + Default> Box<T, A> {
    pub unsafe fn from_non_null(raw: NonNull<T>) -> Self {
        unsafe { Self::from_non_null_in(raw, A::default()) }
    }

    pub unsafe fn from_raw(raw: *mut T) -> Self {
        unsafe { Self::from_raw_in(raw, A::default()) }
    }
}

impl<T: ?Sized, A: Allocator> Box<T, A> {
    pub unsafe fn from_non_null_in(raw: NonNull<T>, alloc: A) -> Self {
        Self { ptr: raw, alloc }
    }

    pub unsafe fn from_raw_in(raw: *mut T, alloc: A) -> Self {
        unsafe { Self::from_non_null_in(NonNull::new_unchecked(raw), alloc) }
    }

    pub fn into_non_null_with_allocator(boxed: Self) -> (NonNull<T>, A) {
        let boxed = ManuallyDrop::new(boxed);
        let ptr = boxed.ptr;
        let alloc = unsafe { core::ptr::read(&boxed.alloc) };
        (ptr, alloc)
    }

    pub fn into_raw_with_allocator(boxed: Self) -> (*mut T, A) {
        let (ptr, alloc) = Self::into_non_null_with_allocator(boxed);
        (ptr.as_ptr(), alloc)
    }

    pub fn into_non_null(boxed: Self) -> NonNull<T> {
        let boxed = ManuallyDrop::new(boxed);
        boxed.ptr
    }

    pub fn into_raw(boxed: Self) -> *mut T {
        Self::into_non_null(boxed).as_ptr()
    }

    pub fn as_mut_ptr(boxed: &mut Self) -> *mut T {
        boxed.ptr.as_ptr()
    }

    pub fn as_ptr(boxed: &Self) -> *const T {
        boxed.ptr.as_ptr()
    }

    pub fn allocator(boxed: &Self) -> &A {
        &boxed.alloc
    }

    pub fn leak<'a>(boxed: Self) -> &'a mut T
    where
        A: 'a,
    {
        let mut boxed = ManuallyDrop::new(boxed);
        unsafe { boxed.ptr.as_mut() }
    }

    pub fn into_pin(boxed: Self) -> Pin<Self> {
        unsafe { Pin::new_unchecked(boxed) }
    }
}

impl<T: ?Sized, A: Allocator> Drop for Box<T, A> {
    fn drop(&mut self) {
        let size = core::mem::size_of_val(&**self);
        if size != 0 {
            let align = core::mem::align_of_val(&**self);
            unsafe {
                let layout = Layout::from_size_align_unchecked(size, align);
                self.alloc.deallocate(self.ptr.cast(), layout);
            }
        }
    }
}

impl<T: ?Sized, A: Allocator> core::ops::Deref for Box<T, A> {
    type Target = T;

    fn deref(&self) -> &T {
        unsafe { self.ptr.as_ref() }
    }
}

impl<T: ?Sized, A: Allocator> core::ops::DerefMut for Box<T, A> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { self.ptr.as_mut() }
    }
}

impl<T: ?Sized, A: Allocator> AsRef<T> for Box<T, A> {
    fn as_ref(&self) -> &T {
        &**self
    }
}

impl<T: ?Sized, A: Allocator> AsMut<T> for Box<T, A> {
    fn as_mut(&mut self) -> &mut T {
        &mut **self
    }
}

impl<T: ?Sized, A: Allocator> core::borrow::Borrow<T> for Box<T, A> {
    fn borrow(&self) -> &T {
        &**self
    }
}

impl<T: ?Sized, A: Allocator> core::borrow::BorrowMut<T> for Box<T, A> {
    fn borrow_mut(&mut self) -> &mut T {
        &mut **self
    }
}

impl<T: Clone, A: Allocator + Clone> Clone for Box<T, A> {
    fn clone(&self) -> Self {
        Self::new_in((**self).clone(), self.alloc.clone())
    }

    fn clone_from(&mut self, source: &Self) {
        **self = (**source).clone();
    }
}

impl<T: Clone, A: Allocator + Clone> Clone for Box<[T], A> {
    fn clone(&self) -> Self {
        (&**self).into_in(self.alloc.clone())
    }

    fn clone_from(&mut self, source: &Self) {
        if self.len() == source.len() {
            self.iter_mut()
                .zip(source.iter())
                .for_each(|(dst, src)| *dst = src.clone());
        } else {
            *self = source.clone();
        }
    }
}

impl<A: Allocator + Clone> Clone for Box<str, A> {
    fn clone(&self) -> Self {
        (&**self).into_in(self.alloc.clone())
    }

    fn clone_from(&mut self, other: &Self) {
        if self.len() == other.len() {
            unsafe {
                core::ptr::copy_nonoverlapping(
                    other.as_bytes().as_ptr(),
                    (**self).as_mut_ptr(),
                    other.len(),
                );
            }
        } else {
            *self = other.clone();
        }
    }
}

impl<A: Allocator + Clone> Clone for Box<core::ffi::CStr, A> {
    fn clone(&self) -> Self {
        (&**self).into_in(self.alloc.clone())
    }
}

// TODO: OsStr, Path

#[cfg(feature = "std")]
impl<T: std::os::fd::AsFd + ?Sized, A: Allocator> std::os::fd::AsFd for Box<T, A> {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        (**self).as_fd()
    }
}

#[cfg(feature = "std")]
impl<T: std::os::fd::AsRawFd + ?Sized, A: Allocator> std::os::fd::AsRawFd for Box<T, A> {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        (**self).as_raw_fd()
    }
}

#[cfg(all(feature = "std", windows))]
impl<T: std::os::windows::io::AsHandle + ?Sized, A: Allocator> std::os::windows::io::AsHandle
    for Box<T, A>
{
    fn as_handle(&self) -> std::os::windows::io::BorrowedHandle<'_> {
        (**self).as_handle()
    }
}

#[cfg(all(feature = "std", windows))]
impl<T: std::os::windows::io::AsSocket + ?Sized, A: Allocator> std::os::windows::io::AsSocket
    for Box<T, A>
{
    fn as_socket(&self) -> std::os::windows::io::BorrowedSocket<'_> {
        (**self).as_handle()
    }
}

impl<T: core::fmt::Debug + ?Sized, A: Allocator> core::fmt::Debug for Box<T, A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        T::fmt(&**self, f)
    }
}

impl<T: core::fmt::Display + ?Sized, A: Allocator> core::fmt::Display for Box<T, A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        T::fmt(&**self, f)
    }
}

impl<T: core::fmt::Pointer + ?Sized, A: Allocator> core::fmt::Pointer for Box<T, A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        core::fmt::Pointer::fmt(&self.ptr, f)
    }
}

impl<T, A: Allocator + Default> Default for Box<[T], A> {
    fn default() -> Self {
        unsafe { Self::new_uninit_slice(0).assume_init() }
    }
}

impl<A: Allocator + Default> Default for Box<str, A> {
    fn default() -> Self {
        let boxed: Box<[u8], A> = Box::default();
        let (ptr, alloc) = Box::into_raw_with_allocator(boxed);
        unsafe { Self::from_raw_in(ptr as _, alloc) }
    }
}

impl<A: Allocator + Default> Default for Box<core::ffi::CStr, A> {
    fn default() -> Self {
        let boxed = Box::<[core::ffi::c_char], A>::new_zeroed_slice(1);
        let (ptr, alloc) = Box::into_raw_with_allocator(boxed);
        unsafe { Box::from_raw_in(ptr as _, alloc) }
    }
}

impl<T: Default, A: Allocator + Default> Default for Box<T, A> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: core::error::Error + ?Sized, A: Allocator> core::error::Error for Box<T, A> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        (**self).source()
    }

    #[allow(deprecated)]
    fn description(&self) -> &str {
        (**self).description()
    }

    #[allow(deprecated)]
    fn cause(&self) -> Option<&dyn core::error::Error> {
        (**self).cause()
    }
}

impl<T: Clone, A: Allocator> FromIn<&[T]> for Box<[T], A> {
    type Alloc = A;

    fn from_in(slice: &[T], alloc: A) -> Self {
        Vec::from_in(slice, alloc).into_boxed_slice()
    }
}

impl<T: Clone, A: Allocator + Default> From<&[T]> for Box<[T], A> {
    fn from(slice: &[T]) -> Self {
        slice.into_in(A::default())
    }
}

impl<T: Clone, A: Allocator> FromIn<&mut [T]> for Box<[T], A> {
    type Alloc = A;

    fn from_in(slice: &mut [T], alloc: A) -> Self {
        Self::from_in(&*slice, alloc)
    }
}

impl<T: Clone, A: Allocator + Default> From<&mut [T]> for Box<[T], A> {
    fn from(slice: &mut [T]) -> Self {
        Self::from(&*slice)
    }
}

impl<A: Allocator> FromIn<&str> for Box<str, A> {
    type Alloc = A;

    fn from_in(s: &str, alloc: A) -> Self {
        let mut dst: Box<[MaybeUninit<u8>], A> = Box::new_uninit_slice_in(s.len(), alloc);
        unsafe {
            core::ptr::copy_nonoverlapping(
                s.as_bytes().as_ptr(),
                (*dst).as_mut_ptr().cast(),
                s.len(),
            );
        }
        let (ptr, alloc) = Box::into_raw_with_allocator(dst);
        unsafe { Self::from_raw_in(ptr as *mut str, alloc) }
    }
}

impl<A: Allocator + Default> From<&str> for Box<str, A> {
    fn from(s: &str) -> Self {
        s.into_in(A::default())
    }
}

impl<A: Allocator> FromIn<&mut str> for Box<str, A> {
    type Alloc = A;

    fn from_in(s: &mut str, alloc: A) -> Self {
        Self::from_in(&*s, alloc)
    }
}

impl<A: Allocator + Default> From<&mut str> for Box<str, A> {
    fn from(s: &mut str) -> Self {
        Self::from(&*s)
    }
}

impl<A: Allocator> FromIn<&core::ffi::CStr> for Box<core::ffi::CStr, A> {
    type Alloc = A;

    fn from_in(s: &core::ffi::CStr, alloc: A) -> Self {
        let boxed: Box<[u8], A> = Box::from_in(s.to_bytes_with_nul(), alloc);
        let (ptr, alloc) = Box::into_raw_with_allocator(boxed);
        unsafe { Box::from_raw_in(ptr as *mut core::ffi::CStr, alloc) }
    }
}

impl<A: Allocator + Default> From<&core::ffi::CStr> for Box<core::ffi::CStr, A> {
    fn from(s: &core::ffi::CStr) -> Self {
        s.into_in(A::default())
    }
}

impl<A: Allocator> FromIn<&mut core::ffi::CStr> for Box<core::ffi::CStr, A> {
    type Alloc = A;

    fn from_in(s: &mut core::ffi::CStr, alloc: A) -> Self {
        Self::from_in(&*s, alloc)
    }
}

impl<A: Allocator + Default> From<&mut core::ffi::CStr> for Box<core::ffi::CStr, A> {
    fn from(s: &mut core::ffi::CStr) -> Self {
        Self::from(&*s)
    }
}

// Orphan rule :/
/*
impl<'a, A: Allocator + Clone> FromIn<&str> for Box<dyn core::error::Error + 'a, A> {
    type Alloc = A;

    fn from_in(s: &str, alloc: A) -> Self {
        Box::from_in(String::from_in(s, alloc.clone()), alloc)
    }
}

impl<'a, A: Allocator + Default> From<&str> for Box<dyn core::error::Error + 'a, A> {
    fn from(s: &str) -> Self {
        String::from_in(s, A::default()).into_in(A::default())
    }
}

impl<'a, A: Allocator + Clone> FromIn<&str> for Box<dyn core::error::Error + Send + Sync + 'a, A> {
    type Alloc = A;

    fn from_in(s: &str, alloc: A) -> Self {
        Box::from_in(String::from_in(s, alloc.clone()), alloc)
    }
}

impl<'a, A: Allocator + Default> From<&str> for Box<dyn core::error::Error + Send + Sync + 'a, A> {
    fn from(s: &str) -> Self {
        String::from_in(s, A::default()).into_in(A::default())
    }
}
*/

impl<T: ?Sized, A: Allocator + 'static> From<Box<T, A>> for Pin<Box<T, A>> {
    fn from(boxed: Box<T, A>) -> Self {
        Box::into_pin(boxed)
    }
}

impl<A: Allocator> From<Box<str, A>> for Box<[u8], A> {
    fn from(boxed: Box<str, A>) -> Self {
        let (ptr, alloc) = Box::into_raw_with_allocator(boxed);
        unsafe { Self::from_raw_in(ptr as _, alloc) }
    }
}

impl<'a, E: core::error::Error + 'a, A: Allocator> FromIn<E>
    for Box<dyn core::error::Error + 'a, A>
{
    type Alloc = A;

    fn from_in(error: E, alloc: A) -> Self {
        let (ptr, alloc) = Box::into_raw_with_allocator(Box::new_in(error, alloc));
        unsafe { Self::from_raw_in(ptr as _, alloc) }
    }
}

// Orphan rule :/
/*
impl<'a, E: core::error::Error + 'a, A: Allocator + Default> From<E> for Box<dyn core::error::Error + 'a, A> {
    fn from(error: E) -> Self {
        Self::from_in(error, A::default())
    }
}
*/

impl<'a, E: core::error::Error + Send + Sync + 'a, A: Allocator> FromIn<E>
    for Box<dyn core::error::Error + Send + Sync + 'a, A>
{
    type Alloc = A;

    fn from_in(error: E, alloc: A) -> Self {
        let (ptr, alloc) = Box::into_raw_with_allocator(Box::new_in(error, alloc));
        unsafe { Self::from_raw_in(ptr as _, alloc) }
    }
}

// Orphan rule :/
/*
impl<'a, E: core::error::Error + Send + Sync + 'a, A: Allocator + Default> From<E> for Box<dyn core::error::Error + Send + Sync + 'a, A> {
    fn from(error: E) -> Self {
        Self::from_in(error, A::default())
    }
}
*/

impl<T, A: Allocator, const N: usize> FromIn<[T; N]> for Box<[T], A> {
    type Alloc = A;

    fn from_in(array: [T; N], alloc: A) -> Self {
        let (ptr, alloc) = Box::into_raw_with_allocator(Box::new_in(array, alloc));
        unsafe { Self::from_raw_in(ptr, alloc) }
    }
}

impl<T, A: Allocator + Default, const N: usize> From<[T; N]> for Box<[T], A> {
    fn from(array: [T; N]) -> Self {
        Self::from_in(array, A::default())
    }
}

impl<T, A: Allocator> FromIn<T> for Box<T, A> {
    type Alloc = A;

    fn from_in(value: T, alloc: A) -> Self {
        Self::new_in(value, alloc)
    }
}

impl<T, A: Allocator + Default> From<T> for Box<T, A> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T, const N: usize, A: Allocator> TryFrom<Box<[T], A>> for Box<[T; N], A> {
    type Error = Box<[T], A>;

    fn try_from(slice: Box<[T], A>) -> Result<Self, Self::Error> {
        if slice.len() == N {
            let (ptr, alloc) = Box::into_raw_with_allocator(slice);
            unsafe { Ok(Self::from_raw_in(ptr as _, alloc)) }
        } else {
            Err(slice)
        }
    }
}

impl<T, A: Allocator> FromIteratorIn<T> for Box<[T], A> {
    type Alloc = A;

    fn from_iter_in<I>(iter: I, alloc: A) -> Self
    where
        I: IntoIterator<Item = T>,
    {
        Vec::<T, A>::from_iter_in(iter, alloc).into_boxed_slice()
    }
}

impl<T, A: Allocator + Default> FromIterator<T> for Box<[T], A> {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = T>,
    {
        Self::from_iter_in(iter, A::default())
    }
}

impl<'a, A: Allocator> FromIteratorIn<&'a str> for Box<str, A> {
    type Alloc = A;

    fn from_iter_in<I>(iter: I, alloc: A) -> Self
    where
        I: IntoIterator<Item = &'a str>,
    {
        String::<A>::from_iter_in(iter, alloc).into_boxed_str()
    }
}

impl<'a, A: Allocator + Default> FromIterator<&'a str> for Box<str, A> {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = &'a str>,
    {
        Self::from_iter_in(iter, A::default())
    }
}

impl<A: Allocator> FromIteratorIn<char> for Box<str, A> {
    type Alloc = A;

    fn from_iter_in<I>(iter: I, alloc: A) -> Self
    where
        I: IntoIterator<Item = char>,
    {
        String::<A>::from_iter_in(iter, alloc).into_boxed_str()
    }
}

impl<A: Allocator + Default> FromIterator<char> for Box<str, A> {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = char>,
    {
        Self::from_iter_in(iter, A::default())
    }
}

impl<'a, A: Allocator> FromIteratorIn<&'a char> for Box<str, A> {
    type Alloc = A;

    fn from_iter_in<I>(iter: I, alloc: A) -> Self
    where
        I: IntoIterator<Item = &'a char>,
    {
        String::<A>::from_iter_in(iter, alloc).into_boxed_str()
    }
}

impl<'a, A: Allocator + Default> FromIterator<&'a char> for Box<str, A> {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = &'a char>,
    {
        Self::from_iter_in(iter, A::default())
    }
}

impl<F, A> core::future::Future for Box<F, A>
where
    F: core::future::Future + Unpin + ?Sized,
    A: Allocator,
{
    type Output = F::Output;

    fn poll(self: Pin<&mut Self>, cx: &mut core::task::Context) -> core::task::Poll<Self::Output> {
        unsafe { Pin::new(&mut **Pin::into_inner_unchecked(self)).poll(cx) }
    }
}

impl<T: core::hash::Hash + ?Sized, A: Allocator> core::hash::Hash for Box<T, A> {
    fn hash<H>(&self, state: &mut H)
    where
        H: core::hash::Hasher,
    {
        (**self).hash(state);
    }
}

impl<T: core::hash::Hasher + ?Sized, A: Allocator> core::hash::Hasher for Box<T, A> {
    fn finish(&self) -> u64 {
        (**self).finish()
    }

    fn write(&mut self, bytes: &[u8]) {
        (**self).write(bytes);
    }

    fn write_u8(&mut self, i: u8) {
        (**self).write_u8(i);
    }

    fn write_u16(&mut self, i: u16) {
        (**self).write_u16(i);
    }

    fn write_u32(&mut self, i: u32) {
        (**self).write_u32(i);
    }

    fn write_u64(&mut self, i: u64) {
        (**self).write_u64(i);
    }

    fn write_u128(&mut self, i: u128) {
        (**self).write_u128(i);
    }

    fn write_usize(&mut self, i: usize) {
        (**self).write_usize(i);
    }

    fn write_i8(&mut self, i: i8) {
        (**self).write_i8(i);
    }

    fn write_i16(&mut self, i: i16) {
        (**self).write_i16(i);
    }

    fn write_i32(&mut self, i: i32) {
        (**self).write_i32(i);
    }

    fn write_i64(&mut self, i: i64) {
        (**self).write_i64(i);
    }

    fn write_i128(&mut self, i: i128) {
        (**self).write_i128(i);
    }

    fn write_isize(&mut self, i: isize) {
        (**self).write_isize(i);
    }

    /*
    fn write_length_prefix(&mut self, len: usize) {
        (**self).write_length_prefix(len);
    }

    fn write_str(&mut self, s: &str) {
        (**self).write_str(s);
    }
    */
}

impl<'a, T, A: Allocator> IntoIterator for &'a Box<[T], A> {
    type IntoIter = core::slice::Iter<'a, T>;
    type Item = &'a T;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, T, A: Allocator> IntoIterator for &'a mut Box<[T], A> {
    type IntoIter = core::slice::IterMut<'a, T>;
    type Item = &'a mut T;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl<T, A: Allocator> IntoIterator for Box<[T], A> {
    type IntoIter = crate::vec::IntoIter<T, A>;
    type Item = T;

    fn into_iter(self) -> Self::IntoIter {
        let vec: crate::vec::Vec<T, A> = self.into();
        vec.into_iter()
    }
}

/* Orphan rule :/
impl<I: Iterator + ?Sized, A: Allocator> Iterator for Box<I, A> {
    type Item = I::Item;

    fn next(&mut self) -> Option<I::Item> {
        (**self).next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (**self).size_hint()
    }

    fn nth(&mut self, n: usize) -> Option<I::Item> {
        (**self).nth(n)
    }
}
*/

impl<T: PartialEq + ?Sized, A: Allocator> PartialEq for Box<T, A> {
    fn eq(&self, other: &Self) -> bool {
        PartialEq::eq(&**self, &**other)
    }
}

impl<T: Eq + ?Sized, A: Allocator> Eq for Box<T, A> {}

impl<T: PartialOrd + ?Sized, A: Allocator> PartialOrd for Box<T, A> {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        PartialOrd::partial_cmp(&**self, &**other)
    }
}

impl<T: Ord + ?Sized, A: Allocator> Ord for Box<T, A> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        Ord::cmp(&**self, &**other)
    }
}

impl<T: ?Sized, A: Allocator> Unpin for Box<T, A> {}

#[cfg(feature = "std")]
impl<T: std::io::Read + ?Sized, A: Allocator> std::io::Read for Box<T, A> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        (**self).read(buf)
    }

    /*
    fn read_buf(&mut self, cursor: std::io::BorrowedCursor) -> std::io::Result<()> {
        (**self).read_buf(cursor)
    }
    */

    fn read_vectored(&mut self, bufs: &mut [std::io::IoSliceMut]) -> std::io::Result<usize> {
        (**self).read_vectored(bufs)
    }

    /*
    fn is_read_vectored(&self) -> bool {
        (**self).is_read_vectored()
    }
    */

    fn read_to_end(&mut self, buf: &mut std::vec::Vec<u8>) -> std::io::Result<usize> {
        (**self).read_to_end(buf)
    }

    fn read_to_string(&mut self, buf: &mut std::string::String) -> std::io::Result<usize> {
        (**self).read_to_string(buf)
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> std::io::Result<()> {
        (**self).read_exact(buf)
    }

    /*
    fn read_buf_exact(&mut self, cursor: std::io::BorrowedCursor) -> std::io::Result<()> {
        (**self).read_buf_exact(cursor)
    }
    */
}

#[cfg(feature = "std")]
impl<T: std::io::BufRead + ?Sized, A: Allocator> std::io::BufRead for Box<T, A> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        (**self).fill_buf()
    }

    fn consume(&mut self, amt: usize) {
        (**self).consume(amt)
    }

    /*
    fn has_data_left(&mut self) -> std::io::Result<bool> {
        (**self).has_data_left()
    }
    */

    fn read_until(&mut self, byte: u8, buf: &mut std::vec::Vec<u8>) -> std::io::Result<usize> {
        (**self).read_until(byte, buf)
    }

    fn skip_until(&mut self, byte: u8) -> std::io::Result<usize> {
        (**self).skip_until(byte)
    }

    fn read_line(&mut self, buf: &mut std::string::String) -> std::io::Result<usize> {
        (**self).read_line(buf)
    }
}

#[cfg(feature = "std")]
impl<T: std::io::Write + ?Sized, A: Allocator> std::io::Write for Box<T, A> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        (**self).write(buf)
    }

    fn write_vectored(&mut self, bufs: &[std::io::IoSlice]) -> std::io::Result<usize> {
        (**self).write_vectored(bufs)
    }

    /*
    fn is_write_vectored(&self) -> bool {
        (**self).is_write_vectored()
    }
    */

    fn flush(&mut self) -> std::io::Result<()> {
        (**self).flush()
    }

    fn write_all(&mut self, buf: &[u8]) -> std::io::Result<()> {
        (**self).write_all(buf)
    }

    /*
    fn write_all_vectored(&mut self, bufs: &mut [std::io::IoSlice]) -> std::io::Result<()> {
        (**self).write_all_vectored(bufs)
    }
    */

    fn write_fmt(&mut self, fmt: core::fmt::Arguments) -> std::io::Result<()> {
        (**self).write_fmt(fmt)
    }
}

#[cfg(feature = "std")]
impl<T: std::io::Seek + ?Sized, A: Allocator> std::io::Seek for Box<T, A> {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        (**self).seek(pos)
    }

    fn rewind(&mut self) -> std::io::Result<()> {
        (**self).rewind()
    }

    /*
    fn stream_len(&mut self) -> std::io::Result<u64> {
        (**self).stream_len()
    }
    */

    fn stream_position(&mut self) -> std::io::Result<u64> {
        (**self).stream_position()
    }

    fn seek_relative(&mut self, offset: i64) -> std::io::Result<()> {
        (**self).seek_relative(offset)
    }
}

#[cfg(feature = "serde")]
impl<T: serde::Serialize, A: Allocator> serde::Serialize for Box<T, A> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        (**self).serialize(serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de, T, A> serde::Deserialize<'de> for Box<T, A>
where
    T: serde::Deserialize<'de>,
    A: Allocator + Default,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(Box::new(T::deserialize(deserializer)?))
    }
}

unsafe impl<T: Send + ?Sized, A: Allocator + Send> Send for Box<T, A> {}

unsafe impl<T: Sync + ?Sized, A: Allocator + Sync> Sync for Box<T, A> {}
