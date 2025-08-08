use crate::alloc::{AllocError, Allocator, Layout};
use crate::boxed::Box;
use crate::clone::CloneToUninit;
use crate::convert::FromIn;
use crate::iter::FromIteratorIn;
use crate::metadata::WithMetadataOfMut;
use crate::reflect::is_copy;
use crate::string::String;
use crate::vec::Vec;
use crate::{alloc_error, is_dangling};
use core::cell::Cell;
use core::marker::PhantomData;
use core::mem::{ManuallyDrop, MaybeUninit};
use core::pin::Pin;
use core::ptr::NonNull;

pub struct Rc<
    T: ?Sized,
    #[cfg(not(feature = "alloc"))] A: Allocator,
    #[cfg(feature = "alloc")] A: Allocator = crate::alloc::Global,
> {
    ptr: NonNull<RcInner<T>>,
    phantom: PhantomData<RcInner<T>>,
    alloc: A,
}

pub struct Weak<
    T: ?Sized,
    #[cfg(not(feature = "alloc"))] A: Allocator,
    #[cfg(feature = "alloc")] A: Allocator = crate::alloc::Global,
> {
    ptr: NonNull<RcInner<T>>,
    alloc: A,
}

#[repr(C)]
struct RcInner<T: ?Sized> {
    strong: Cell<usize>,
    weak: Cell<usize>,
    value: T,
}

struct WeakInner<'a> {
    weak: &'a Cell<usize>,
    strong: &'a Cell<usize>,
}

trait RcInnerPtr {
    fn weak_ref(&self) -> &Cell<usize>;
    fn strong_ref(&self) -> &Cell<usize>;

    fn strong(&self) -> usize {
        self.strong_ref().get()
    }

    fn inc_strong(&self) {
        let strong = self.strong();

        unsafe {
            crate::assume(strong != 0);
        }

        let strong = strong.wrapping_add(1);

        #[cold]
        fn panic_on_overflow() -> ! {
            panic!("Rc reference count overflowed");
        }

        if strong == 0 {
            panic_on_overflow();
        }

        self.strong_ref().set(strong);
    }

    fn dec_strong(&self) {
        self.strong_ref().set(self.strong() - 1);
    }

    fn weak(&self) -> usize {
        self.weak_ref().get()
    }

    fn inc_weak(&self) {
        let weak = self.weak();

        unsafe {
            crate::assume(weak != 0);
        }

        let weak = weak.wrapping_add(1);

        #[cold]
        fn panic_on_overflow() -> ! {
            panic!("Rc weak count overflowed");
        }

        if weak == 0 {
            panic_on_overflow();
        }

        self.weak_ref().set(weak);
    }

    fn dec_weak(&self) {
        self.weak_ref().set(self.weak() - 1);
    }
}

impl<T: core::panic::RefUnwindSafe + ?Sized, A: Allocator + core::panic::UnwindSafe>
    core::panic::UnwindSafe for Rc<T, A>
{
}

impl<T: core::panic::RefUnwindSafe + ?Sized, A: Allocator + core::panic::UnwindSafe>
    core::panic::RefUnwindSafe for Rc<T, A>
{
}

impl<T: ?Sized, A: Allocator> Rc<T, A> {
    fn inner(&self) -> &RcInner<T> {
        unsafe { self.ptr.as_ref() }
    }

    fn into_inner_with_allocator(this: Self) -> (NonNull<RcInner<T>>, A) {
        let this = ManuallyDrop::new(this);
        (this.ptr, unsafe { core::ptr::read(&this.alloc) })
    }

    unsafe fn from_inner_in(ptr: NonNull<RcInner<T>>, alloc: A) -> Self {
        Self {
            ptr,
            phantom: PhantomData,
            alloc,
        }
    }

    unsafe fn from_ptr_in(ptr: *mut RcInner<T>, alloc: A) -> Self {
        unsafe { Self::from_inner_in(NonNull::new_unchecked(ptr), alloc) }
    }

    #[inline(never)]
    unsafe fn drop_slow(&mut self) {
        let _weak = Weak {
            ptr: self.ptr,
            alloc: &self.alloc,
        };

        unsafe { core::ptr::drop_in_place(&mut (*self.ptr.as_ptr()).value) }
    }
}

impl<T, A: Allocator + Default> Rc<T, A> {
    pub fn new(value: T) -> Self {
        Self::new_in(value, A::default())
    }

    pub fn new_uninit() -> Rc<MaybeUninit<T>, A> {
        Self::new_uninit_in(A::default())
    }

    pub fn new_zeroed() -> Rc<MaybeUninit<T>, A> {
        Self::new_zeroed_in(A::default())
    }

    pub fn try_new(value: T) -> Result<Self, AllocError> {
        Self::try_new_in(value, A::default())
    }

    pub fn try_new_uninit() -> Result<Rc<MaybeUninit<T>, A>, AllocError> {
        Self::try_new_uninit_in(A::default())
    }

    pub fn try_new_zeroed() -> Result<Rc<MaybeUninit<T>, A>, AllocError> {
        Self::try_new_zeroed_in(A::default())
    }

    pub fn pin(value: T) -> Pin<Self> {
        Self::pin_in(value, A::default())
    }
}

impl<T, A: Allocator> Rc<T, A> {
    pub fn new_in(value: T, alloc: A) -> Self {
        match Self::try_new_in(value, alloc) {
            Ok(rc) => rc,
            Err(_) => alloc_error(Layout::new::<RcInner<T>>()),
        }
    }

    pub fn new_cyclic_in<F>(data_fn: F, alloc: A) -> Self
    where
        F: FnOnce(&Weak<T, A>) -> T,
    {
        let (uninit_raw_ptr, alloc) =
            Box::into_raw_with_allocator(Box::<RcInner<T>, A>::new_uninit_in(alloc));
        let uninit_raw_ptr: *mut RcInner<MaybeUninit<T>> = uninit_raw_ptr.cast();
        let init_ptr: NonNull<RcInner<T>> = unsafe {
            core::ptr::write(
                core::ptr::addr_of_mut!((*uninit_raw_ptr).strong),
                Cell::new(0),
            );
            core::ptr::write(
                core::ptr::addr_of_mut!((*uninit_raw_ptr).weak),
                Cell::new(1),
            );
            NonNull::new_unchecked(uninit_raw_ptr.cast())
        };

        let weak = Weak {
            ptr: init_ptr,
            alloc,
        };
        let data = data_fn(&weak);

        unsafe {
            let inner = init_ptr.as_ptr();
            core::ptr::write(core::ptr::addr_of_mut!((*inner).value), data);

            let prev_value = (*inner).strong.get();
            debug_assert_eq!(prev_value, 0, "No prior strong references should exist");
            (*inner).strong.set(1);

            let alloc = weak.into_raw_with_allocator().1;

            Rc::from_inner_in(init_ptr, alloc)
        }
    }

    pub fn new_uninit_in(alloc: A) -> Rc<MaybeUninit<T>, A> {
        match Self::try_new_uninit_in(alloc) {
            Ok(rc) => rc,
            Err(_) => alloc_error(Layout::new::<MaybeUninit<RcInner<T>>>()),
        }
    }

    pub fn new_zeroed_in(alloc: A) -> Rc<MaybeUninit<T>, A> {
        match Self::try_new_uninit_in(alloc) {
            Ok(rc) => rc,
            Err(_) => alloc_error(Layout::new::<MaybeUninit<RcInner<T>>>()),
        }
    }

    pub fn try_new_in(value: T, alloc: A) -> Result<Self, AllocError> {
        let (ptr, alloc) = Box::into_raw_with_allocator(Box::try_new_in(
            RcInner {
                strong: Cell::new(1),
                weak: Cell::new(1),
                value,
            },
            alloc,
        )?);
        Ok(unsafe { Self::from_inner_in(NonNull::new_unchecked(ptr), alloc) })
    }

    pub fn try_new_uninit_in(alloc: A) -> Result<Rc<MaybeUninit<T>, A>, AllocError> {
        let boxed: Box<MaybeUninit<T>, A> = Box::try_new_uninit_in(alloc)?;
        let (ptr, alloc) = Box::into_raw_with_allocator(boxed);
        unsafe {
            let ptr: *mut RcInner<MaybeUninit<T>> = ptr.cast();
            core::ptr::write(core::ptr::addr_of_mut!((*ptr).strong), Cell::new(1));
            core::ptr::write(core::ptr::addr_of_mut!((*ptr).weak), Cell::new(1));
            Ok(Rc::from_inner_in(NonNull::new_unchecked(ptr), alloc))
        }
    }

    pub fn try_new_zeroed_in(alloc: A) -> Result<Rc<MaybeUninit<T>, A>, AllocError> {
        let boxed: Box<MaybeUninit<T>, A> = Box::try_new_zeroed_in(alloc)?;
        let (ptr, alloc) = Box::into_raw_with_allocator(boxed);
        unsafe {
            let ptr: *mut RcInner<MaybeUninit<T>> = ptr.cast();
            core::ptr::write(core::ptr::addr_of_mut!((*ptr).strong), Cell::new(1));
            core::ptr::write(core::ptr::addr_of_mut!((*ptr).weak), Cell::new(1));
            Ok(Rc::from_inner_in(NonNull::new_unchecked(ptr), alloc))
        }
    }

    pub fn pin_in(value: T, alloc: A) -> Pin<Self> {
        unsafe { Pin::new_unchecked(Self::new_in(value, alloc)) }
    }

    pub fn try_unwrap(this: Self) -> Result<T, Self> {
        if Rc::strong_count(&this) == 1 {
            let this = ManuallyDrop::new(this);
            let val: T = unsafe { core::ptr::read(&**this) };
            let alloc: A = unsafe { core::ptr::read(&this.alloc) };
            this.inner().dec_strong();
            let _weak = Weak {
                ptr: this.ptr,
                alloc,
            };
            Ok(val)
        } else {
            Err(this)
        }
    }

    pub fn into_inner(this: Self) -> Option<T> {
        Rc::try_unwrap(this).ok()
    }
}

impl<T, A: Allocator + Default> Rc<[T], A> {
    pub fn new_uninit_slice(len: usize) -> Rc<[MaybeUninit<T>], A> {
        Self::new_uninit_slice_in(len, A::default())
    }

    pub fn new_zeroed_slice(len: usize) -> Rc<[MaybeUninit<T>], A> {
        Self::new_zeroed_slice_in(len, A::default())
    }

    pub fn try_new_uninit_slice(len: usize) -> Result<Rc<[MaybeUninit<T>], A>, AllocError> {
        Self::try_new_uninit_slice_in(len, A::default())
    }

    pub fn try_new_zeroed_slice(len: usize) -> Result<Rc<[MaybeUninit<T>], A>, AllocError> {
        Self::try_new_zeroed_slice_in(len, A::default())
    }
}

impl<T, A: Allocator> Rc<[T], A> {
    unsafe fn allocate_for_slice_in(len: usize, alloc: &A) -> *mut RcInner<[T]> {
        unsafe {
            Self::allocate_for_layout(
                Layout::array::<T>(len).unwrap(),
                |layout| alloc.allocate(layout),
                |mem| {
                    core::ptr::slice_from_raw_parts_mut(mem.cast::<T>(), len) as *mut RcInner<[T]>
                },
            )
        }
    }

    unsafe fn try_allocate_for_slice_in(
        len: usize,
        alloc: &A,
    ) -> Result<*mut RcInner<[T]>, AllocError> {
        unsafe {
            Self::try_allocate_for_layout(
                Layout::array::<T>(len).unwrap(),
                |layout| alloc.allocate(layout),
                |mem| {
                    core::ptr::slice_from_raw_parts_mut(mem.cast::<T>(), len) as *mut RcInner<[T]>
                },
            )
        }
    }

    pub fn new_uninit_slice_in(len: usize, alloc: A) -> Rc<[MaybeUninit<T>], A> {
        unsafe {
            Rc::from_ptr_in(
                Rc::<[MaybeUninit<T>], A>::allocate_for_slice_in(len, &alloc),
                alloc,
            )
        }
    }

    pub fn new_zeroed_slice_in(len: usize, alloc: A) -> Rc<[MaybeUninit<T>], A> {
        unsafe {
            Rc::from_ptr_in(
                Rc::<[MaybeUninit<T>], A>::allocate_for_layout(
                    Layout::array::<T>(len).unwrap(),
                    |layout| alloc.allocate_zeroed(layout),
                    |mem| {
                        core::ptr::slice_from_raw_parts_mut(mem.cast::<T>(), len)
                            as *mut RcInner<[MaybeUninit<T>]>
                    },
                ),
                alloc,
            )
        }
    }

    pub fn try_new_uninit_slice_in(
        len: usize,
        alloc: A,
    ) -> Result<Rc<[MaybeUninit<T>], A>, AllocError> {
        unsafe {
            Ok(Rc::from_ptr_in(
                Rc::<[MaybeUninit<T>], A>::try_allocate_for_slice_in(len, &alloc)?,
                alloc,
            ))
        }
    }

    pub fn try_new_zeroed_slice_in(
        len: usize,
        alloc: A,
    ) -> Result<Rc<[MaybeUninit<T>], A>, AllocError> {
        unsafe {
            Ok(Rc::from_ptr_in(
                Rc::<[MaybeUninit<T>], A>::try_allocate_for_layout(
                    Layout::array::<T>(len).unwrap(),
                    |layout| alloc.allocate_zeroed(layout),
                    |mem| {
                        core::ptr::slice_from_raw_parts_mut(mem.cast::<T>(), len)
                            as *mut RcInner<[MaybeUninit<T>]>
                    },
                )?,
                alloc,
            ))
        }
    }

    pub fn into_array<const N: usize>(self) -> Option<Rc<[T; N], A>> {
        if self.len() == N {
            let (ptr, alloc) = Self::into_raw_with_allocator(self);
            Some(unsafe { Rc::from_raw_in(ptr as *const [T; N], alloc) })
        } else {
            None
        }
    }
}

impl<T: ?Sized, A: Allocator + Default> Rc<T, A> {
    pub unsafe fn from_raw(ptr: *const T) -> Self {
        unsafe { Self::from_raw_in(ptr, A::default()) }
    }

    pub fn into_raw(this: Self) -> *const T {
        Self::into_raw_with_allocator(this).0
    }
}

impl<T: ?Sized, A: Allocator> Rc<T, A> {
    unsafe fn allocate_for_layout(
        value_layout: Layout,
        allocate: impl FnOnce(Layout) -> Result<NonNull<[u8]>, AllocError>,
        mem_to_rc_inner: impl FnOnce(*mut u8) -> *mut RcInner<T>,
    ) -> *mut RcInner<T> {
        let layout = rc_inner_layout_for_value_layout(value_layout);
        unsafe {
            Self::try_allocate_for_layout(value_layout, allocate, mem_to_rc_inner)
                .unwrap_or_else(|_| alloc_error(layout))
        }
    }

    unsafe fn try_allocate_for_layout(
        value_layout: Layout,
        allocate: impl FnOnce(Layout) -> Result<NonNull<[u8]>, AllocError>,
        mem_to_rc_inner: impl FnOnce(*mut u8) -> *mut RcInner<T>,
    ) -> Result<*mut RcInner<T>, AllocError> {
        let layout = rc_inner_layout_for_value_layout(value_layout);
        let ptr = allocate(layout)?;
        let inner = mem_to_rc_inner(ptr.cast().as_ptr());
        unsafe {
            core::ptr::write(core::ptr::addr_of_mut!((*inner).strong), Cell::new(1));
            core::ptr::write(core::ptr::addr_of_mut!((*inner).weak), Cell::new(1));
        }
        Ok(inner)
    }

    unsafe fn allocate_for_ptr_in(ptr: *const T, alloc: &A) -> *mut RcInner<T> {
        unsafe {
            Self::allocate_for_layout(
                Layout::for_value(&*ptr),
                |layout| alloc.allocate(layout),
                |mem| mem.with_metadata_of_mut(ptr as *const RcInner<T>),
            )
        }
    }

    pub fn strong_count(this: &Self) -> usize {
        this.inner().strong()
    }

    pub fn weak_count(this: &Self) -> usize {
        this.inner().weak() - 1
    }

    pub unsafe fn from_raw_in(ptr: *const T, alloc: A) -> Self {
        let offset = unsafe { data_offset(ptr) };
        let rc_ptr = unsafe { ptr.byte_sub(offset) as *mut RcInner<T> };
        unsafe { Self::from_ptr_in(rc_ptr, alloc) }
    }

    pub fn into_raw_with_allocator(this: Self) -> (*const T, A) {
        let this = ManuallyDrop::new(this);
        let ptr = Self::as_ptr(&this);
        let alloc = unsafe { core::ptr::read(&this.alloc) };
        (ptr, alloc)
    }

    pub fn as_ptr(this: &Self) -> *const T {
        let ptr: *mut RcInner<T> = NonNull::as_ptr(this.ptr);
        unsafe { core::ptr::addr_of!((*ptr).value) }
    }

    pub fn allocator(this: &Self) -> &A {
        &this.alloc
    }

    pub fn is_unique(this: &Self) -> bool {
        Self::weak_count(this) == 0 && Self::strong_count(this) == 1
    }

    pub fn get_mut(this: &mut Self) -> Option<&mut T> {
        if Self::is_unique(this) {
            unsafe { Some(Self::get_mut_unchecked(this)) }
        } else {
            None
        }
    }

    pub unsafe fn get_mut_unchecked(this: &mut Self) -> &mut T {
        unsafe { &mut (*this.ptr.as_ptr()).value }
    }

    pub fn ptr_eq(this: &Self, other: &Self) -> bool {
        core::ptr::addr_eq(this.ptr.as_ptr(), other.ptr.as_ptr())
    }
}

impl<T: ?Sized, A: Allocator + Clone + Default> Rc<T, A> {
    pub unsafe fn increment_strong_count(ptr: *const T) {
        unsafe { Self::increment_strong_count_in(ptr, A::default()) }
    }

    pub unsafe fn decrement_strong_count(ptr: *const T) {
        unsafe { Self::decrement_strong_count_in(ptr, A::default()) }
    }
}

impl<T: ?Sized, A: Allocator + Clone> Rc<T, A> {
    pub unsafe fn increment_strong_count_in(ptr: *const T, alloc: A) {
        let rc = unsafe { ManuallyDrop::new(Rc::<T, A>::from_raw_in(ptr, alloc)) };
        let _rc_clone: ManuallyDrop<_> = rc.clone();
    }

    pub unsafe fn decrement_strong_count_in(ptr: *const T, alloc: A) {
        unsafe {
            drop(Self::from_raw_in(ptr, alloc));
        }
    }

    pub fn downgrade(this: &Self) -> Weak<T, A> {
        this.inner().inc_weak();
        debug_assert!(!is_dangling(this.ptr.as_ptr()));
        Weak {
            ptr: this.ptr,
            alloc: this.alloc.clone(),
        }
    }
}

impl<T, A: Allocator> Rc<MaybeUninit<T>, A> {
    pub unsafe fn assume_init(self) -> Rc<T, A> {
        let (ptr, alloc) = Rc::into_inner_with_allocator(self);
        unsafe { Rc::from_inner_in(ptr.cast(), alloc) }
    }
}

impl<T, A: Allocator> Rc<[MaybeUninit<T>], A> {
    pub unsafe fn assume_init(self) -> Rc<[T], A> {
        let (ptr, alloc) = Rc::into_inner_with_allocator(self);
        unsafe { Rc::from_ptr_in(ptr.as_ptr() as _, alloc) }
    }
}

impl<T, A> Rc<T, A>
where
    T: CloneToUninit + ?Sized,
    A: Allocator + Clone,
{
    pub fn make_mut(this: &mut Rc<T, A>) -> &mut T {
        let size_of_val = core::mem::size_of_val::<T>(&**this);

        if Rc::strong_count(this) != 1 {
            let this_data_ref: &T = &**this;
            let mut in_progress: UniqueRcUninit<T, A> =
                UniqueRcUninit::new(this_data_ref, this.alloc.clone());
            let initialized_clone = unsafe {
                this_data_ref.clone_to_uninit(in_progress.data_ptr().cast());
                in_progress.into_rc()
            };
            *this = initialized_clone;
        } else if Rc::weak_count(this) != 0 {
            let mut in_progress: UniqueRcUninit<T, A> =
                UniqueRcUninit::new(&**this, this.alloc.clone());
            unsafe {
                core::ptr::copy_nonoverlapping(
                    core::ptr::from_ref(&**this).cast::<u8>(),
                    in_progress.data_ptr().cast::<u8>(),
                    size_of_val,
                );
                this.inner().dec_strong();
                this.inner().dec_weak();
                core::ptr::write(this, in_progress.into_rc());
            }
        }

        unsafe { &mut this.ptr.as_mut().value }
    }
}

impl<T, A> Rc<T, A>
where
    T: Clone,
    A: Allocator,
{
    pub fn unwrap_or_clone(this: Self) -> T {
        Rc::try_unwrap(this).unwrap_or_else(|rc| (*rc).clone())
    }
}

impl<A: Allocator> Rc<dyn core::any::Any, A> {
    pub fn downcast<T: core::any::Any>(self) -> Result<Rc<T, A>, Self> {
        if (*self).is::<T>() {
            Ok(unsafe { Self::downcast_unchecked(self) })
        } else {
            Err(self)
        }
    }

    pub unsafe fn downcast_unchecked<T: core::any::Any>(self) -> Rc<T, A> {
        unsafe {
            let (ptr, alloc) = Rc::into_inner_with_allocator(self);
            Rc::from_inner_in(ptr.cast(), alloc)
        }
    }
}

struct UniqueRcUninit<T: ?Sized, A: Allocator> {
    ptr: NonNull<RcInner<T>>,
    layout_for_value: Layout,
    alloc: A,
}

impl<T: ?Sized, A: Allocator> UniqueRcUninit<T, A> {
    fn new(for_value: &T, alloc: A) -> Self {
        let layout = Layout::for_value(for_value);
        let ptr = unsafe {
            Rc::<T, A>::allocate_for_layout(
                layout,
                |layout_for_rc_inner| alloc.allocate(layout_for_rc_inner),
                |mem| mem.with_metadata_of_mut(core::ptr::from_ref(for_value) as *const RcInner<T>),
            )
        };
        Self {
            ptr: unsafe { NonNull::new_unchecked(ptr) },
            layout_for_value: layout,
            alloc,
        }
    }

    fn data_ptr(&mut self) -> *mut T {
        let offset = data_offset_align(self.layout_for_value.align());
        unsafe { self.ptr.as_ptr().byte_add(offset) as *mut T }
    }

    unsafe fn into_rc(self) -> Rc<T, A> {
        let this = ManuallyDrop::new(self);
        let ptr = this.ptr;
        let alloc = unsafe { core::ptr::read(&this.alloc) };

        unsafe { Rc::from_ptr_in(ptr.as_ptr(), alloc) }
    }
}

impl<T: ?Sized, A: Allocator> Drop for UniqueRcUninit<T, A> {
    fn drop(&mut self) {
        unsafe {
            self.alloc.deallocate(
                self.ptr.cast(),
                rc_inner_layout_for_value_layout(self.layout_for_value),
            );
        }
    }
}

impl<T, A: Allocator + Default> Weak<T, A> {
    pub fn new() -> Self {
        Self::new_in(A::default())
    }
}

impl<T, A: Allocator> Weak<T, A> {
    pub const fn new_in(alloc: A) -> Weak<T, A> {
        let ptr = unsafe { NonNull::new_unchecked(core::ptr::without_provenance_mut(usize::MAX)) };
        Self { ptr, alloc }
    }
}

impl<T: ?Sized, A: Allocator + Default> Weak<T, A> {
    pub unsafe fn from_raw(ptr: *const T) -> Self {
        unsafe { Self::from_raw_in(ptr, A::default()) }
    }

    pub fn into_raw(self) -> *const T {
        ManuallyDrop::new(self).as_ptr()
    }
}

impl<T: ?Sized, A: Allocator> Weak<T, A> {
    fn inner(&self) -> Option<WeakInner<'_>> {
        if is_dangling(self.ptr.as_ptr()) {
            None
        } else {
            Some(unsafe {
                let ptr = self.ptr.as_ptr();
                WeakInner {
                    strong: &(*ptr).strong,
                    weak: &(*ptr).weak,
                }
            })
        }
    }

    pub fn allocator(&self) -> &A {
        &self.alloc
    }

    pub fn as_ptr(&self) -> *const T {
        let ptr: *mut RcInner<T> = NonNull::as_ptr(self.ptr);

        if is_dangling(ptr) {
            ptr as *const T
        } else {
            unsafe { core::ptr::addr_of!((*ptr).value) }
        }
    }

    pub fn into_raw_with_allocator(self) -> (*const T, A) {
        let this = ManuallyDrop::new(self);
        let result = this.as_ptr();
        let alloc = unsafe { core::ptr::read(&this.alloc) };
        (result, alloc)
    }

    pub unsafe fn from_raw_in(ptr: *const T, alloc: A) -> Self {
        let ptr = if is_dangling(ptr) {
            ptr as *mut RcInner<T>
        } else {
            let offset = unsafe { data_offset(ptr) };
            unsafe { ptr.byte_sub(offset) as *mut RcInner<T> }
        };

        Weak {
            ptr: unsafe { NonNull::new_unchecked(ptr) },
            alloc,
        }
    }

    pub fn upgrade(&self) -> Option<Rc<T, A>>
    where
        A: Clone,
    {
        let inner = self.inner()?;

        if inner.strong() == 0 {
            None
        } else {
            unsafe {
                inner.inc_strong();
                Some(Rc::from_inner_in(self.ptr, self.alloc.clone()))
            }
        }
    }

    pub fn strong_count(&self) -> usize {
        if let Some(inner) = self.inner() {
            inner.strong()
        } else {
            0
        }
    }

    pub fn weak_count(&self) -> usize {
        if let Some(inner) = self.inner()
            && inner.strong() > 0
        {
            inner.weak() - 1
        } else {
            0
        }
    }

    pub fn ptr_eq(&self, other: &Self) -> bool {
        core::ptr::addr_eq(self.ptr.as_ptr(), other.ptr.as_ptr())
    }
}

unsafe fn data_offset<T: ?Sized>(ptr: *const T) -> usize {
    unsafe { data_offset_align(core::mem::align_of_val(&*ptr)) }
}

fn data_offset_align(align: usize) -> usize {
    unsafe {
        Layout::from_size_align(0, align)
            .and_then(|padding| Layout::new::<RcInner<()>>().extend(padding))
            .unwrap_unchecked()
            .1
    }
}

fn rc_inner_layout_for_value_layout(layout: Layout) -> Layout {
    Layout::new::<RcInner<()>>()
        .extend(layout)
        .unwrap()
        .0
        .pad_to_align()
}

impl<T: ?Sized> RcInnerPtr for RcInner<T> {
    fn weak_ref(&self) -> &Cell<usize> {
        &self.weak
    }

    fn strong_ref(&self) -> &Cell<usize> {
        &self.strong
    }
}

impl<'a> RcInnerPtr for WeakInner<'a> {
    fn weak_ref(&self) -> &Cell<usize> {
        self.weak
    }

    fn strong_ref(&self) -> &Cell<usize> {
        self.strong
    }
}

impl<T: ?Sized, A: Allocator + Clone> Clone for Weak<T, A> {
    fn clone(&self) -> Self {
        if let Some(inner) = self.inner() {
            inner.inc_weak();
        }
        Weak {
            ptr: self.ptr,
            alloc: self.alloc.clone(),
        }
    }
}

impl<T: ?Sized, A: Allocator> core::fmt::Debug for Weak<T, A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.write_str("(Weak)")
    }
}

impl<T, A: Allocator + Default> Default for Weak<T, A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: ?Sized, A: Allocator> Drop for Weak<T, A> {
    fn drop(&mut self) {
        let inner = if let Some(inner) = self.inner() {
            inner
        } else {
            return;
        };

        inner.dec_weak();

        if inner.weak() == 0 {
            unsafe {
                self.alloc
                    .deallocate(self.ptr.cast(), Layout::for_value(self.ptr.as_ref()));
            }
        }
    }
}

impl<T: ?Sized, A: Allocator> core::borrow::Borrow<T> for Rc<T, A> {
    fn borrow(&self) -> &T {
        &self.inner().value
    }
}

impl<T: ?Sized, A: Allocator> AsRef<T> for Rc<T, A> {
    fn as_ref(&self) -> &T {
        &self.inner().value
    }
}

impl<T: ?Sized, A: Allocator> core::ops::Deref for Rc<T, A> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.inner().value
    }
}

impl<T: ?Sized, A: Allocator + Clone> Clone for Rc<T, A> {
    fn clone(&self) -> Self {
        unsafe {
            self.inner().inc_strong();
            Self::from_inner_in(self.ptr, self.alloc.clone())
        }
    }
}

impl<T: ?Sized, A: Allocator> Drop for Rc<T, A> {
    fn drop(&mut self) {
        unsafe {
            self.inner().dec_strong();
            if self.inner().strong() == 0 {
                self.drop_slow();
            }
        }
    }
}

#[cfg(feature = "std")]
impl<T: std::os::fd::AsFd + ?Sized, A: Allocator> std::os::fd::AsFd for Rc<T, A> {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        (**self).as_fd()
    }
}

#[cfg(feature = "std")]
impl<T: std::os::fd::AsRawFd + ?Sized, A: Allocator> std::os::fd::AsRawFd for Rc<T, A> {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        (**self).as_raw_fd()
    }
}

#[cfg(all(feature = "std", windows))]
impl<T: std::os::windows::io::AsHandle + ?Sized, A: Allocator> std::os::windows::io::AsHandle
    for Rc<T, A>
{
    fn as_handle(&self) -> std::os::windows::io::BorrowedHandle<'_> {
        (**self).as_handle()
    }
}

#[cfg(all(feature = "std", windows))]
impl<T: std::os::windows::io::AsSocket + ?Sized, A: Allocator> std::os::windows::io::AsSocket
    for Rc<T, A>
{
    fn as_socket(&self) -> std::os::windows::io::BorrowedSocket<'_> {
        (**self).as_handle()
    }
}

impl<T: ?Sized + core::fmt::Debug, A: Allocator> core::fmt::Debug for Rc<T, A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        core::fmt::Debug::fmt(&**self, f)
    }
}

impl<T: ?Sized + core::fmt::Display, A: Allocator> core::fmt::Display for Rc<T, A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        core::fmt::Display::fmt(&**self, f)
    }
}

impl<T: ?Sized, A: Allocator> core::fmt::Pointer for Rc<T, A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        core::fmt::Pointer::fmt(&Self::as_ptr(self), f)
    }
}

impl<T: Default, A: Allocator + Default> Default for Rc<T, A> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T, A: Allocator + Default> Default for Rc<[T], A> {
    fn default() -> Self {
        unsafe { Self::new_uninit_slice(0).assume_init() }
    }
}

impl<A: Allocator + Default> Default for Rc<str, A> {
    fn default() -> Self {
        unsafe {
            let (ptr, alloc) =
                Rc::into_raw_with_allocator(Rc::<[u8], A>::new_uninit_slice(0).assume_init());
            Self::from_raw_in(ptr as *const str, alloc)
        }
    }
}

impl<A: Allocator + Default> Default for Rc<core::ffi::CStr, A> {
    fn default() -> Self {
        unsafe {
            let (ptr, alloc) =
                Rc::into_raw_with_allocator(Rc::<[u8], A>::new_zeroed_slice(1).assume_init());
            Self::from_raw_in(ptr as *const core::ffi::CStr, alloc)
        }
    }
}

impl<T, A> core::hash::Hash for Rc<T, A>
where
    T: core::hash::Hash + ?Sized,
    A: Allocator,
{
    fn hash<H>(&self, state: &mut H)
    where
        H: core::hash::Hasher,
    {
        (**self).hash(state)
    }
}

impl<T, A1, A2> PartialEq<Rc<T, A2>> for Rc<T, A1>
where
    T: PartialEq + ?Sized,
    A1: Allocator,
    A2: Allocator,
{
    fn eq(&self, other: &Rc<T, A2>) -> bool {
        PartialEq::eq(&**self, &**other)
    }
}

impl<T: Eq + ?Sized, A: Allocator> Eq for Rc<T, A> {}

impl<T, A1, A2> PartialOrd<Rc<T, A2>> for Rc<T, A1>
where
    T: PartialOrd + ?Sized,
    A1: Allocator,
    A2: Allocator,
{
    fn partial_cmp(&self, other: &Rc<T, A2>) -> Option<core::cmp::Ordering> {
        PartialOrd::partial_cmp(&**self, &**other)
    }
}

impl<T: Ord + ?Sized, A: Allocator> Ord for Rc<T, A> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        Ord::cmp(&**self, &**other)
    }
}

impl<T: Clone, A: Allocator> FromIn<&[T]> for Rc<[T], A> {
    type Alloc = A;

    fn from_in(slice: &[T], alloc: A) -> Self {
        let len = slice.len();
        let (ptr, mut alloc) = Rc::into_raw_with_allocator(Self::new_uninit_slice_in(len, alloc));
        let ptr = ptr as *mut [MaybeUninit<T>] as *mut [T] as *mut T;
        if is_copy::<T>() {
            unsafe {
                core::ptr::copy_nonoverlapping(slice.as_ptr(), ptr, len);
            }
        } else {
            struct DropOnPanic<T, A: Allocator> {
                ptr: *mut T,
                alloc: A,
                len: usize,
                cap: usize,
            }

            impl<T, A: Allocator> Drop for DropOnPanic<T, A> {
                fn drop(&mut self) {
                    unsafe {
                        core::ptr::drop_in_place(core::ptr::slice_from_raw_parts_mut(
                            self.ptr, self.len,
                        ));
                        let ptr = self.ptr as *mut MaybeUninit<T>;
                        let ptr =
                            core::ptr::slice_from_raw_parts(ptr as *mut MaybeUninit<T>, self.cap);
                        drop(Rc::<[MaybeUninit<T>], &A>::from_raw_in(ptr, &self.alloc));
                    }
                }
            }

            let mut guard = DropOnPanic {
                ptr,
                alloc,
                len: 0,
                cap: len,
            };
            let src = slice.as_ptr();

            unsafe {
                while guard.len != guard.cap {
                    core::ptr::write(guard.ptr.add(guard.len), (*src.add(guard.len)).clone());
                    guard.len += 1;
                }
            }

            let guard = ManuallyDrop::new(guard);
            alloc = unsafe { core::ptr::read(&guard.alloc) };
        }
        unsafe { Self::from_raw_in(core::ptr::slice_from_raw_parts(ptr, len), alloc) }
    }
}

impl<T: Clone, A: Allocator + Default> From<&[T]> for Rc<[T], A> {
    fn from(slice: &[T]) -> Self {
        Self::from_in(slice, A::default())
    }
}

impl<T: Clone, A: Allocator> FromIn<&mut [T]> for Rc<[T], A> {
    type Alloc = A;

    fn from_in(slice: &mut [T], alloc: A) -> Self {
        Self::from_in(&*slice, alloc)
    }
}

impl<T: Clone, A: Allocator + Default> From<&mut [T]> for Rc<[T], A> {
    fn from(slice: &mut [T]) -> Self {
        Self::from_in(&*slice, A::default())
    }
}

impl<A: Allocator> FromIn<&str> for Rc<str, A> {
    type Alloc = A;

    fn from_in(s: &str, alloc: A) -> Self {
        let (ptr, alloc) = Rc::into_raw_with_allocator(Rc::<[u8], A>::from_in(s.as_bytes(), alloc));
        unsafe { Self::from_raw_in(ptr as *const str, alloc) }
    }
}

impl<A: Allocator + Default> From<&str> for Rc<str, A> {
    fn from(s: &str) -> Self {
        Self::from_in(s, A::default())
    }
}

impl<A: Allocator> FromIn<&mut str> for Rc<str, A> {
    type Alloc = A;

    fn from_in(s: &mut str, alloc: A) -> Self {
        Self::from_in(&*s, alloc)
    }
}

impl<A: Allocator + Default> From<&mut str> for Rc<str, A> {
    fn from(s: &mut str) -> Self {
        Self::from_in(&*s, A::default())
    }
}

impl<A: Allocator> FromIn<&core::ffi::CStr> for Rc<core::ffi::CStr, A> {
    type Alloc = A;

    fn from_in(s: &core::ffi::CStr, alloc: A) -> Self {
        let (ptr, alloc) =
            Rc::into_raw_with_allocator(Rc::<[u8], A>::from_in(s.to_bytes_with_nul(), alloc));
        unsafe { Self::from_raw_in(ptr as *const core::ffi::CStr, alloc) }
    }
}

impl<A: Allocator + Default> From<&core::ffi::CStr> for Rc<core::ffi::CStr, A> {
    fn from(s: &core::ffi::CStr) -> Self {
        Self::from_in(s, A::default())
    }
}

impl<A: Allocator> FromIn<&mut core::ffi::CStr> for Rc<core::ffi::CStr, A> {
    type Alloc = A;

    fn from_in(s: &mut core::ffi::CStr, alloc: A) -> Self {
        Self::from_in(&*s, alloc)
    }
}

impl<A: Allocator + Default> From<&mut core::ffi::CStr> for Rc<core::ffi::CStr, A> {
    fn from(s: &mut core::ffi::CStr) -> Self {
        Self::from_in(&*s, A::default())
    }
}

// TODO: From for OsStr and Path

impl<T: ?Sized, A1: Allocator, A2: Allocator> FromIn<Box<T, A2>> for Rc<T, A1> {
    type Alloc = A1;

    fn from_in(boxed: Box<T, A2>, alloc: A1) -> Self {
        unsafe {
            let value_size = core::mem::size_of_val(&*boxed);
            let ptr = Self::allocate_for_ptr_in(&*boxed, &alloc);

            core::ptr::copy_nonoverlapping(
                Box::as_ptr(&boxed) as *const u8,
                core::ptr::addr_of_mut!((*ptr).value) as *mut u8,
                value_size,
            );

            let (bptr, box_alloc) = Box::into_raw_with_allocator(boxed);
            let boxed = Box::from_raw_in(bptr as *mut ManuallyDrop<T>, box_alloc);
            drop(boxed);

            Self::from_ptr_in(ptr, alloc)
        }
    }
}

impl<T: ?Sized, A: Allocator> From<Box<T, A>> for Rc<T, A> {
    fn from(boxed: Box<T, A>) -> Self {
        unsafe {
            let value_size = core::mem::size_of_val(&*boxed);
            let ptr = Self::allocate_for_ptr_in(&*boxed, Box::allocator(&boxed));

            core::ptr::copy_nonoverlapping(
                Box::as_ptr(&boxed) as *const u8,
                core::ptr::addr_of_mut!((*ptr).value) as *mut u8,
                value_size,
            );

            let (bptr, alloc) = Box::into_raw_with_allocator(boxed);
            let boxed = Box::from_raw_in(bptr as *mut ManuallyDrop<T>, alloc.by_ref());
            drop(boxed);

            Self::from_ptr_in(ptr, alloc)
        }
    }
}

impl<A: Allocator> From<Rc<str, A>> for Rc<[u8], A> {
    fn from(rc: Rc<str, A>) -> Self {
        let (ptr, alloc) = Rc::into_raw_with_allocator(rc);
        unsafe { Self::from_raw_in(ptr as *const [u8], alloc) }
    }
}

impl<A1: Allocator, A2: Allocator> FromIn<String<A2>> for Rc<str, A1> {
    type Alloc = A1;

    fn from_in(s: String<A2>, alloc: A1) -> Self {
        Self::from_in(s.as_str(), alloc)
    }
}

impl<A: Allocator> From<String<A>> for Rc<str, A> {
    fn from(s: String<A>) -> Self {
        unsafe {
            let value_size = core::mem::size_of_val(s.as_str());
            let ptr = Self::allocate_for_ptr_in(s.as_str(), s.allocator());

            core::ptr::copy_nonoverlapping(
                s.as_ptr(),
                core::ptr::addr_of_mut!((*ptr).value) as *mut u8,
                value_size,
            );

            let (sptr, len, cap, alloc) = s.into_raw_parts_with_alloc();
            drop(String::from_raw_parts_in(sptr, len, cap, &alloc));

            Self::from_ptr_in(ptr, alloc)
        }
    }
}

impl<T, A1: Allocator, A2: Allocator> FromIn<Vec<T, A2>> for Rc<[T], A1> {
    type Alloc = A1;

    fn from_in(vec: Vec<T, A2>, alloc: A1) -> Self {
        unsafe {
            let value_size = core::mem::size_of_val(vec.as_slice());
            let ptr = Self::allocate_for_ptr_in(vec.as_slice(), &alloc);

            core::ptr::copy_nonoverlapping(
                vec.as_ptr() as *const u8,
                core::ptr::addr_of_mut!((*ptr).value) as *mut u8,
                value_size,
            );

            let (vptr, len, cap, vec_alloc) = vec.into_raw_parts_with_alloc();
            drop(Vec::from_raw_parts_in(
                vptr as *mut ManuallyDrop<T>,
                len,
                cap,
                &vec_alloc,
            ));

            Self::from_ptr_in(ptr, alloc)
        }
    }
}

impl<T, A: Allocator> From<Vec<T, A>> for Rc<[T], A> {
    fn from(vec: Vec<T, A>) -> Self {
        unsafe {
            let value_size = core::mem::size_of_val(vec.as_slice());
            let ptr = Self::allocate_for_ptr_in(vec.as_slice(), vec.allocator());

            core::ptr::copy_nonoverlapping(
                vec.as_ptr() as *const u8,
                core::ptr::addr_of_mut!((*ptr).value) as *mut u8,
                value_size,
            );

            let (vptr, len, cap, alloc) = vec.into_raw_parts_with_alloc();
            drop(Vec::from_raw_parts_in(
                vptr as *mut ManuallyDrop<T>,
                len,
                cap,
                &alloc,
            ));

            Self::from_ptr_in(ptr, alloc)
        }
    }
}

impl<T, A: Allocator> FromIn<T> for Rc<T, A> {
    type Alloc = A;

    fn from_in(value: T, alloc: A) -> Self {
        Self::new_in(value, alloc)
    }
}

impl<T, A: Allocator + Default> From<T> for Rc<T, A> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T, A: Allocator, const N: usize> FromIn<[T; N]> for Rc<[T], A> {
    type Alloc = A;

    fn from_in(array: [T; N], alloc: A) -> Self {
        unsafe {
            let (ptr, alloc) = Rc::into_raw_with_allocator(Self::new_uninit_slice_in(N, alloc));
            let ptr = ptr as *mut [MaybeUninit<T>] as *mut [T] as *mut T;
            core::ptr::copy_nonoverlapping(array.as_ptr(), ptr, N);
            core::mem::forget(array);
            Self::from_raw_in(core::ptr::slice_from_raw_parts(ptr, N), alloc)
        }
    }
}

impl<T, A: Allocator + Default, const N: usize> From<[T; N]> for Rc<[T], A> {
    fn from(array: [T; N]) -> Self {
        Self::from_in(array, A::default())
    }
}

impl<T, A: Allocator, const N: usize> TryFrom<Rc<[T], A>> for Rc<[T; N], A> {
    type Error = Rc<[T], A>;

    fn try_from(slice: Rc<[T], A>) -> Result<Self, Self::Error> {
        if slice.len() == N {
            let (ptr, alloc) = Rc::into_raw_with_allocator(slice);
            Ok(unsafe { Rc::from_raw_in(ptr as *const [T; N], alloc) })
        } else {
            Err(slice)
        }
    }
}

impl<T, A: Allocator> FromIteratorIn<T> for Rc<[T], A> {
    type Alloc = A;

    fn from_iter_in<I: IntoIterator<Item = T>>(iter: I, alloc: A) -> Self {
        Vec::<T, A>::from_iter_in(iter, alloc).into()
    }
}

impl<T, A: Allocator + Default> FromIterator<T> for Rc<[T], A> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self::from_iter_in(iter, A::default())
    }
}

#[cfg(feature = "serde")]
impl<T: serde::Serialize + ?Sized, A: Allocator> serde::Serialize for Rc<T, A> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        (**self).serialize(serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de, T: serde::Deserialize<'de>, A: Allocator + Default> serde::Deserialize<'de> for Rc<T, A> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(Self::new(T::deserialize(deserializer)?))
    }
}
