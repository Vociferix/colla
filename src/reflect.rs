use core::cell::Cell;
use core::marker::PhantomData;

struct IsCopy<'a, T> {
    is_copy: &'a Cell<bool>,
    _marker: PhantomData<T>,
}

impl<T> Clone for IsCopy<'_, T> {
    fn clone(&self) -> Self {
        self.is_copy.set(false);
        IsCopy {
            is_copy: self.is_copy,
            _marker: PhantomData,
        }
    }
}

impl<T: Copy> Copy for IsCopy<'_, T> {}

/// Poor man's specialization for `Copy`.
///
/// Returns `true` iff `T` implements `Copy`. You can't directly
/// make use of the `Copy` trait if this returns `true`, but you
/// can do things like call `core::ptr::copy_nonoverlapping`
/// instead of `Clone::clone`.
///
/// # Example:
/// ```ignore
/// fn clone_or_copy<T: Clone>(value: T) -> T {
///     if is_copy::<T>() {
///         unsafe {
///             let mut dst = MaybeUninit::uninit();
///             core::ptr::copy_nonoverlapping(&value, dst.as_mut_ptr(), 1);
///             dst.assume_init()
///         }
///     } else {
///         value.clone()
///     }
/// }
/// ```
#[inline(always)]
pub(crate) fn is_copy<T>() -> bool {
    let is_copy = Cell::new(true);
    let _ = [IsCopy::<T> {
        is_copy: &is_copy,
        _marker: PhantomData,
    }]
    .clone();
    is_copy.get()
}

struct IsSliceIter<'a, T> {
    is_slice_iter: &'a Cell<bool>,
    _marker: PhantomData<T>,
}

impl<T> Clone for IsSliceIter<'_, T> {
    fn clone(&self) -> Self {
        self.is_slice_iter.set(false);
        IsSliceIter {
            is_slice_iter: self.is_slice_iter,
            _marker: PhantomData,
        }
    }
}

impl<U> Copy for IsSliceIter<'_, core::slice::Iter<'_, U>> {}

fn is_slice_iter<T>() -> bool {
    let is_slice_iter = Cell::new(true);
    let _ = [IsSliceIter::<T> {
        is_slice_iter: &is_slice_iter,
        _marker: PhantomData,
    }]
    .clone();
    is_slice_iter.get()
}

/// Poor man's specialization over iterators for `core::slice::Iter`
///
/// Returns a slice if the passed iterator is a slice iterator. Otherwise
/// returns `None`.
pub(crate) fn try_iter_as_slice<'a, I, T>(iter: &I) -> Option<&'a [T]>
where
    I: Iterator<Item = &'a T>,
{
    if is_slice_iter::<I>() {
        unsafe { Some(core::mem::transmute::<_, &'a core::slice::Iter<'a, T>>(iter).as_slice()) }
    } else {
        None
    }
}
