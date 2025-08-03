use crate::alloc::{Allocator, Layout, LayoutError};
use crate::boxed::Box;
use crate::collections::{TryReserveError, TryReserveErrorKind};
use crate::{alloc_error, assume};
use core::mem::{ManuallyDrop, MaybeUninit};
use core::ptr::NonNull;

pub struct RawVec<
    T,
    #[cfg(not(feature = "alloc"))] A: Allocator,
    #[cfg(feature = "alloc")] A: Allocator = crate::alloc::Global,
> {
    ptr: NonNull<T>,
    cap: usize,
    alloc: A,
}

unsafe impl<T: Send, A: Allocator + Send> Send for RawVec<T, A> {}

unsafe impl<T: Sync, A: Allocator + Sync> Sync for RawVec<T, A> {}

impl<T, A: Allocator + Default> RawVec<T, A> {
    pub fn new() -> Self {
        Self::new_in(A::default())
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self::with_capacity_in(capacity, A::default())
    }

    pub fn with_capacity_zeroed(capacity: usize) -> Self {
        Self::with_capacity_zeroed_in(capacity, A::default())
    }

    pub unsafe fn from_parts(ptr: NonNull<T>, capacity: usize) -> Self {
        unsafe { Self::from_parts_in(ptr, capacity, A::default()) }
    }

    pub unsafe fn from_raw_parts(ptr: *mut T, capacity: usize) -> Self {
        unsafe { Self::from_raw_parts_in(ptr, capacity, A::default()) }
    }

    pub fn into_parts(self) -> (NonNull<T>, usize) {
        let (ptr, cap, _) = Self::into_parts_with_alloc(self);
        (ptr, cap)
    }

    pub fn into_raw_parts(self) -> (*mut T, usize) {
        let (ptr, cap, _) = Self::into_raw_parts_with_alloc(self);
        (ptr, cap)
    }
}

impl<T, A: Allocator> RawVec<T, A> {
    pub(crate) const MIN_NON_ZERO_CAP: usize = if core::mem::size_of::<T>() == 1 {
        8
    } else if core::mem::size_of::<T>() <= 1024 {
        4
    } else {
        1
    };

    pub const fn new_in(alloc: A) -> Self {
        Self {
            ptr: NonNull::dangling(),
            cap: 0,
            alloc,
        }
    }

    pub fn with_capacity_in(capacity: usize, alloc: A) -> Self {
        Self::allocate_in(capacity, alloc, false)
    }

    pub fn with_capacity_zeroed_in(capacity: usize, alloc: A) -> Self {
        Self::allocate_in(capacity, alloc, true)
    }

    pub fn try_with_capacity_in(capacity: usize, alloc: A) -> Result<Self, TryReserveError> {
        Self::try_allocate_in(capacity, alloc, false)
    }

    pub fn try_with_capacity_zeroed_in(capacity: usize, alloc: A) -> Result<Self, TryReserveError> {
        Self::try_allocate_in(capacity, alloc, true)
    }

    pub unsafe fn into_box(self, len: usize) -> Box<[MaybeUninit<T>], A> {
        debug_assert!(
            len <= self.capacity(),
            "`len` must be smaller than or equal to `self.capacity()`",
        );

        let this = ManuallyDrop::new(self);
        unsafe {
            let slice = core::slice::from_raw_parts_mut(this.ptr() as *mut MaybeUninit<T>, len);
            Box::<[MaybeUninit<T>], A>::from_raw_in(slice, core::ptr::read(&this.alloc))
        }
    }

    #[inline(always)]
    fn allocate_in(capacity: usize, alloc: A, zeroed: bool) -> Self {
        if core::mem::size_of::<T>() == 0 || capacity == 0 {
            Self::new_in(alloc)
        } else {
            let layout = match Layout::array::<T>(capacity) {
                Ok(layout) => layout,
                Err(_) => capacity_overflow(),
            };
            if alloc_guard(layout.size()).is_err() {
                capacity_overflow();
            }
            let result = if zeroed {
                alloc.allocate_zeroed(layout)
            } else {
                alloc.allocate(layout)
            };
            let ptr = match result {
                Ok(ptr) => ptr,
                Err(_) => alloc_error(layout),
            };

            Self {
                ptr: unsafe { NonNull::new_unchecked(ptr.cast().as_ptr()) },
                cap: capacity,
                alloc,
            }
        }
    }

    #[inline(always)]
    fn try_allocate_in(capacity: usize, alloc: A, zeroed: bool) -> Result<Self, TryReserveError> {
        if core::mem::size_of::<T>() == 0 || capacity == 0 {
            Ok(Self::new_in(alloc))
        } else {
            let layout = match Layout::array::<T>(capacity) {
                Ok(layout) => layout,
                Err(_) => {
                    return Err(TryReserveErrorKind::CapacityOverflow.into());
                }
            };
            alloc_guard(layout.size())?;
            let result = if zeroed {
                alloc.allocate_zeroed(layout)
            } else {
                alloc.allocate(layout)
            };
            let ptr = match result {
                Ok(ptr) => ptr,
                Err(_) => {
                    return Err(TryReserveErrorKind::AllocError {
                        layout,
                        non_exhaustive: (),
                    }
                    .into());
                }
            };

            Ok(Self {
                ptr: unsafe { NonNull::new_unchecked(ptr.cast().as_ptr()) },
                cap: capacity,
                alloc,
            })
        }
    }

    pub unsafe fn from_parts_in(ptr: NonNull<T>, capacity: usize, alloc: A) -> Self {
        Self {
            ptr,
            cap: capacity,
            alloc,
        }
    }

    pub unsafe fn from_raw_parts_in(ptr: *mut T, capacity: usize, alloc: A) -> Self {
        Self {
            ptr: unsafe { NonNull::new_unchecked(ptr) },
            cap: capacity,
            alloc,
        }
    }

    pub fn into_parts_with_alloc(self) -> (NonNull<T>, usize, A) {
        let this = ManuallyDrop::new(self);
        let ptr = this.ptr;
        let cap = this.cap;
        let alloc = unsafe { core::ptr::read(&this.alloc) };
        (ptr, cap, alloc)
    }

    pub fn into_raw_parts_with_alloc(self) -> (*mut T, usize, A) {
        let (ptr, cap, alloc) = Self::into_parts_with_alloc(self);
        (ptr.as_ptr(), cap, alloc)
    }

    pub fn non_null(&self) -> NonNull<T> {
        self.ptr
    }

    pub fn ptr(&self) -> *mut T {
        self.ptr.as_ptr()
    }

    pub const fn capacity(&self) -> usize {
        if core::mem::size_of::<T>() == 0 {
            usize::MAX
        } else {
            self.cap
        }
    }

    pub fn allocator(&self) -> &A {
        &self.alloc
    }

    fn current_memory(&self) -> Option<(NonNull<u8>, Layout)> {
        if core::mem::size_of::<T>() == 0 || self.cap == 0 {
            None
        } else {
            unsafe {
                let layout = Layout::array::<T>(self.cap).unwrap_unchecked();
                Some((self.ptr.cast(), layout))
            }
        }
    }

    #[inline(always)]
    pub fn reserve(&mut self, len: usize, additional: usize) {
        #[cold]
        #[inline(always)]
        fn do_reserve_and_handle<T, A: Allocator>(
            this: &mut RawVec<T, A>,
            len: usize,
            additional: usize,
        ) {
            handle_reserve(this.grow_amortized(len, additional));
        }

        if self.needs_to_grow(len, additional) {
            do_reserve_and_handle(self, len, additional);
        }
    }

    pub fn reserve_for_push(&mut self, len: usize) {
        handle_reserve(self.grow_amortized(len, 1));
    }

    pub fn try_reserve(&mut self, len: usize, additional: usize) -> Result<(), TryReserveError> {
        if self.needs_to_grow(len, additional) {
            self.grow_amortized(len, additional)
        } else {
            Ok(())
        }
    }

    pub fn reserve_exact(&mut self, len: usize, additional: usize) {
        handle_reserve(self.try_reserve_exact(len, additional));
    }

    pub fn try_reserve_exact(
        &mut self,
        len: usize,
        additional: usize,
    ) -> Result<(), TryReserveError> {
        if self.needs_to_grow(len, additional) {
            self.grow_exact(len, additional)
        } else {
            Ok(())
        }
    }

    pub fn try_reserve_for_push(&mut self, len: usize) -> Result<(), TryReserveError> {
        self.grow_amortized(len, 1)
    }

    pub fn shrink_to_fit(&mut self, cap: usize) {
        handle_reserve(self.shrink(cap));
    }

    fn needs_to_grow(&self, len: usize, additional: usize) -> bool {
        additional > self.capacity().wrapping_sub(len)
    }

    fn set_ptr_and_cap(&mut self, ptr: NonNull<[u8]>, cap: usize) {
        self.ptr = unsafe { NonNull::new_unchecked(ptr.cast().as_ptr()) };
        self.cap = cap;
    }

    fn grow_amortized(&mut self, len: usize, additional: usize) -> Result<(), TryReserveError> {
        debug_assert!(additional > 0);

        if core::mem::size_of::<T>() == 0 {
            return Err(TryReserveErrorKind::CapacityOverflow.into());
        }

        let required_cap = len
            .checked_add(additional)
            .ok_or(TryReserveErrorKind::CapacityOverflow)?;

        let cap = core::cmp::max(self.cap * 2, required_cap);
        let cap = core::cmp::max(Self::MIN_NON_ZERO_CAP, cap);

        let new_layout = Layout::array::<T>(cap);

        let ptr = finish_grow(new_layout, self.current_memory(), &mut self.alloc)?;
        self.set_ptr_and_cap(ptr, cap);
        Ok(())
    }

    fn grow_exact(&mut self, len: usize, additional: usize) -> Result<(), TryReserveError> {
        if core::mem::size_of::<T>() == 0 {
            return Err(TryReserveErrorKind::CapacityOverflow.into());
        }

        let cap = len
            .checked_add(additional)
            .ok_or(TryReserveErrorKind::CapacityOverflow)?;
        let new_layout = Layout::array::<T>(cap);

        let ptr = finish_grow(new_layout, self.current_memory(), &mut self.alloc)?;
        self.set_ptr_and_cap(ptr, cap);
        Ok(())
    }

    fn shrink(&mut self, cap: usize) -> Result<(), TryReserveError> {
        assert!(
            cap <= self.capacity(),
            "Tried to shrink to a larger capacity"
        );

        let (ptr, layout) = if let Some(mem) = self.current_memory() {
            mem
        } else {
            return Ok(());
        };

        let ptr = unsafe {
            let new_layout = Layout::array::<T>(cap).unwrap_unchecked();
            self.alloc.shrink(ptr, layout, new_layout).map_err(|_| {
                TryReserveErrorKind::AllocError {
                    layout: new_layout,
                    non_exhaustive: (),
                }
            })?
        };
        self.set_ptr_and_cap(ptr, cap);
        Ok(())
    }
}

fn finish_grow<A: Allocator>(
    new_layout: Result<Layout, LayoutError>,
    current_memory: Option<(NonNull<u8>, Layout)>,
    alloc: &mut A,
) -> Result<NonNull<[u8]>, TryReserveError> {
    let new_layout = new_layout.map_err(|_| TryReserveErrorKind::CapacityOverflow)?;

    alloc_guard(new_layout.size())?;

    let memory = if let Some((ptr, old_layout)) = current_memory {
        debug_assert_eq!(old_layout.align(), new_layout.align());
        unsafe {
            assume(old_layout.align() == new_layout.align());
            alloc.grow(ptr, old_layout, new_layout)
        }
    } else {
        alloc.allocate(new_layout)
    };

    memory.map_err(|_| {
        TryReserveErrorKind::AllocError {
            layout: new_layout,
            non_exhaustive: (),
        }
        .into()
    })
}

impl<T, A: Allocator> Drop for RawVec<T, A> {
    #[inline(always)]
    fn drop(&mut self) {
        if let Some((ptr, layout)) = self.current_memory() {
            unsafe { self.alloc.deallocate(ptr, layout) }
        }
    }
}

#[inline(always)]
fn handle_reserve(result: Result<(), TryReserveError>) {
    match result.map_err(|e| e.kind()) {
        Err(TryReserveErrorKind::CapacityOverflow) => capacity_overflow(),
        Err(TryReserveErrorKind::AllocError { layout, .. }) => alloc_error(layout),
        Ok(()) => {}
    }
}

fn alloc_guard(alloc_size: usize) -> Result<(), TryReserveError> {
    if usize::BITS < 64 && alloc_size > isize::MAX as usize {
        Err(TryReserveErrorKind::CapacityOverflow.into())
    } else {
        Ok(())
    }
}

fn capacity_overflow() -> ! {
    panic!("capacity overflow");
}
