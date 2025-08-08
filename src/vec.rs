use crate::alloc::Allocator;
use crate::boxed::Box;
use crate::collections::TryReserveError;
use crate::convert::FromIn;
use crate::iter::FromIteratorIn;
use crate::raw_vec::RawVec;
use crate::reflect::{is_copy, try_iter_as_slice};
use core::mem::{ManuallyDrop, MaybeUninit};
use core::ptr::NonNull;

pub struct Vec<
    T,
    #[cfg(not(feature = "alloc"))] A: Allocator,
    #[cfg(feature = "alloc")] A: Allocator = crate::alloc::Global,
> {
    raw: RawVec<T, A>,
    len: usize,
}

pub struct Drain<
    'a,
    T: 'a,
    #[cfg(not(feature = "alloc"))] A: Allocator + 'a,
    #[cfg(feature = "alloc")] A: Allocator + 'a = crate::alloc::Global,
> {
    tail_start: usize,
    tail_len: usize,
    iter: core::slice::Iter<'a, T>,
    vec: NonNull<Vec<T, A>>,
}

pub struct ExtractIf<
    'a,
    T,
    F,
    #[cfg(not(feature = "alloc"))] A: Allocator,
    #[cfg(feature = "alloc")] A: Allocator = crate::alloc::Global,
> {
    vec: &'a mut Vec<T, A>,
    idx: usize,
    end: usize,
    del: usize,
    old_len: usize,
    pred: F,
}

pub struct Splice<
    'a,
    I: Iterator + 'a,
    #[cfg(not(feature = "alloc"))] A: Allocator + 'a,
    #[cfg(feature = "alloc")] A: Allocator + 'a = crate::alloc::Global,
> {
    drain: ManuallyDrop<Drain<'a, I::Item, A>>,
    replace_with: I,
}

pub struct IntoIter<
    T,
    #[cfg(not(feature = "alloc"))] A: Allocator,
    #[cfg(feature = "alloc")] A: Allocator = crate::alloc::Global,
> {
    buf: NonNull<T>,
    phantom: core::marker::PhantomData<T>,
    cap: usize,
    alloc: ManuallyDrop<A>,
    ptr: NonNull<T>,
    end: *const T,
}

impl<T, A: Allocator + Default> Vec<T, A> {
    pub fn new() -> Self {
        Self::new_in(A::default())
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self::with_capacity_in(capacity, A::default())
    }

    pub fn try_with_capacity(capacity: usize) -> Result<Self, TryReserveError> {
        Self::try_with_capacity_in(capacity, A::default())
    }

    pub unsafe fn from_parts(ptr: NonNull<T>, length: usize, capacity: usize) -> Self {
        unsafe { Self::from_parts_in(ptr, length, capacity, A::default()) }
    }

    pub unsafe fn from_raw_parts(ptr: *mut T, length: usize, capacity: usize) -> Self {
        unsafe { Self::from_raw_parts_in(ptr, length, capacity, A::default()) }
    }

    pub fn into_parts(self) -> (NonNull<T>, usize, usize) {
        let (ptr, len, cap, _) = Self::into_parts_with_alloc(self);
        (ptr, len, cap)
    }

    pub fn into_raw_parts(self) -> (*mut T, usize, usize) {
        let (ptr, len, cap, _) = Self::into_raw_parts_with_alloc(self);
        (ptr, len, cap)
    }
}

impl<T, A: Allocator> Vec<T, A> {
    pub const fn new_in(alloc: A) -> Self {
        Self {
            raw: RawVec::new_in(alloc),
            len: 0,
        }
    }

    pub fn with_capacity_in(capacity: usize, alloc: A) -> Self {
        Self {
            raw: RawVec::with_capacity_in(capacity, alloc),
            len: 0,
        }
    }

    pub fn try_with_capacity_in(capacity: usize, alloc: A) -> Result<Self, TryReserveError> {
        Ok(Self {
            raw: RawVec::try_with_capacity_in(capacity, alloc)?,
            len: 0,
        })
    }

    pub unsafe fn from_parts_in(ptr: NonNull<T>, length: usize, capacity: usize, alloc: A) -> Self {
        Self {
            raw: unsafe { RawVec::from_parts_in(ptr, capacity, alloc) },
            len: length,
        }
    }

    pub unsafe fn from_raw_parts_in(ptr: *mut T, length: usize, capacity: usize, alloc: A) -> Self {
        Self {
            raw: unsafe { RawVec::from_raw_parts_in(ptr, capacity, alloc) },
            len: length,
        }
    }

    pub fn into_parts_with_alloc(self) -> (NonNull<T>, usize, usize, A) {
        unsafe {
            let len = self.len();
            let this = ManuallyDrop::new(self);
            let (ptr, cap, alloc) = RawVec::into_parts_with_alloc(core::ptr::read(&this.raw));
            (ptr, len, cap, alloc)
        }
    }

    pub fn into_raw_parts_with_alloc(self) -> (*mut T, usize, usize, A) {
        unsafe {
            let len = self.len();
            let this = ManuallyDrop::new(self);
            let (ptr, cap, alloc) = RawVec::into_raw_parts_with_alloc(core::ptr::read(&this.raw));
            (ptr, len, cap, alloc)
        }
    }

    pub fn allocator(&self) -> &A {
        self.raw.allocator()
    }

    pub fn as_non_null(&mut self) -> NonNull<T> {
        self.raw.non_null()
    }

    pub fn as_ptr(&self) -> *const T {
        self.raw.ptr()
    }

    pub fn as_mut_ptr(&mut self) -> *mut T {
        self.raw.ptr()
    }

    pub fn as_slice(&self) -> &[T] {
        unsafe { core::slice::from_raw_parts(self.as_ptr(), self.len) }
    }

    pub fn as_mut_slice(&mut self) -> &mut [T] {
        unsafe { core::slice::from_raw_parts_mut(self.as_mut_ptr(), self.len) }
    }

    pub const fn capacity(&self) -> usize {
        self.raw.capacity()
    }

    pub fn reserve(&mut self, additional: usize) {
        self.raw.reserve(self.len, additional);
    }

    pub fn reserve_exact(&mut self, additional: usize) {
        self.raw.reserve_exact(self.len, additional);
    }

    pub fn try_reserve(&mut self, additional: usize) -> Result<(), TryReserveError> {
        self.raw.try_reserve(self.len, additional)
    }

    pub fn try_reserve_exact(&mut self, additional: usize) -> Result<(), TryReserveError> {
        self.raw.try_reserve_exact(self.len, additional)
    }

    pub fn shrink_to_fit(&mut self) {
        self.raw.shrink_to_fit(self.len);
    }

    pub fn shrink_to(&mut self, min_capacity: usize) {
        self.raw.shrink_to_fit(Ord::max(self.len, min_capacity));
    }

    pub fn into_boxed_slice(mut self) -> Box<[T], A> {
        unsafe {
            self.shrink_to_fit();
            let this = ManuallyDrop::new(self);
            let raw = core::ptr::read(&this.raw);
            let len = this.len;
            raw.into_box(len).assume_init()
        }
    }

    pub fn truncate(&mut self, len: usize) {
        unsafe {
            if len > self.len {
                return;
            }

            let remaining_len = self.len - len;
            let s = core::ptr::slice_from_raw_parts_mut(self.as_mut_ptr().add(len), remaining_len);
            self.len = len;
            core::ptr::drop_in_place(s);
        }
    }

    pub unsafe fn set_len(&mut self, new_len: usize) {
        debug_assert!(new_len <= self.capacity());

        self.len = new_len;
    }

    pub fn swap_remove(&mut self, index: usize) -> T {
        #[cold]
        fn assert_failed(index: usize, len: usize) -> ! {
            panic!("swap_remove index (is {index}) should be < len (is {len})");
        }

        let len = self.len();
        if index >= len {
            assert_failed(index, len);
        }
        unsafe {
            let value = core::ptr::read(self.as_ptr().add(index));
            let base_ptr = self.as_mut_ptr();
            core::ptr::copy(base_ptr.add(len - 1), base_ptr.add(index), 1);
            self.set_len(len - 1);
            value
        }
    }

    pub fn insert(&mut self, index: usize, element: T) {
        #[cold]
        fn assert_failed(index: usize, len: usize) -> ! {
            panic!("insertion index (is {index}) should be <= len (is {len})");
        }

        let len = self.len();
        if index > len {
            assert_failed(index, len);
        }

        if len == self.raw.capacity() {
            self.raw.reserve_for_push(len);
        }

        unsafe {
            {
                let p = self.as_mut_ptr().add(index);
                if index < len {
                    core::ptr::copy(p, p.add(1), len - index);
                }
                core::ptr::write(p, element)
            }
            self.set_len(len + 1);
        }
    }

    pub fn remove(&mut self, index: usize) -> T {
        #[cold]
        fn assert_failed(index: usize, len: usize) -> ! {
            panic!("removal index (is {index}) should be < len (is {len})");
        }

        let len = self.len();
        if index >= len {
            assert_failed(index, len);
        }

        unsafe {
            let ret;
            {
                let ptr = self.as_mut_ptr().add(index);
                ret = core::ptr::read(ptr);
                core::ptr::copy(ptr.add(1), ptr, len - index - 1);
            }
            self.set_len(len - 1);
            ret
        }
    }

    pub fn retain<F>(&mut self, mut f: F)
    where
        F: FnMut(&T) -> bool,
    {
        self.retain_mut(|elem| f(elem))
    }

    pub fn retain_mut<F>(&mut self, mut f: F)
    where
        F: FnMut(&mut T) -> bool,
    {
        let original_len = self.len;
        if original_len == 0 {
            return;
        }

        unsafe {
            self.set_len(0);
        }

        struct BackshiftOnDrop<'a, T, A: Allocator> {
            v: &'a mut Vec<T, A>,
            processed_len: usize,
            deleted_cnt: usize,
            original_len: usize,
        }

        impl<T, A: Allocator> Drop for BackshiftOnDrop<'_, T, A> {
            fn drop(&mut self) {
                if self.deleted_cnt > 0 {
                    unsafe {
                        core::ptr::copy(
                            self.v.as_ptr().add(self.processed_len),
                            self.v
                                .as_mut_ptr()
                                .add(self.processed_len - self.deleted_cnt),
                            self.original_len - self.processed_len,
                        );
                    }
                }

                unsafe {
                    self.v.set_len(self.original_len - self.deleted_cnt);
                }
            }
        }

        let mut g = BackshiftOnDrop {
            v: self,
            processed_len: 0,
            deleted_cnt: 0,
            original_len,
        };

        fn process_loop<F, T, A: Allocator, const DELETED: bool>(
            original_len: usize,
            f: &mut F,
            g: &mut BackshiftOnDrop<'_, T, A>,
        ) where
            F: FnMut(&mut T) -> bool,
        {
            while g.processed_len != original_len {
                let cur = unsafe { &mut *g.v.as_mut_ptr().add(g.processed_len) };
                if !f(cur) {
                    g.processed_len += 1;
                    g.deleted_cnt += 1;
                    unsafe { core::ptr::drop_in_place(cur) };
                    if DELETED {
                        continue;
                    } else {
                        break;
                    }
                }
                if DELETED {
                    unsafe {
                        let hole_slot = g.v.as_mut_ptr().add(g.processed_len - g.deleted_cnt);
                        core::ptr::copy_nonoverlapping(cur, hole_slot, 1);
                    }
                }
                g.processed_len += 1;
            }
        }

        process_loop::<F, T, A, false>(original_len, &mut f, &mut g);

        process_loop::<F, T, A, true>(original_len, &mut f, &mut g);

        drop(g);
    }

    pub fn retain_unstable<F>(&mut self, mut f: F)
    where
        F: FnMut(&T) -> bool,
    {
        self.retain_unstable_mut(|elem| f(elem));
    }

    pub fn retain_unstable_mut<F>(&mut self, mut f: F)
    where
        F: FnMut(&mut T) -> bool,
    {
        unsafe {
            let mut cur = self.as_mut_ptr();
            let mut end = cur.add(self.len);

            while cur != end {
                if !f(&mut *cur) {
                    // Pop elements off the back until we find one that should be retained.
                    // This way, we don't move elements around in memory more than needed
                    // and the element that ends up at `cur` is one that will be retained.
                    loop {
                        end = end.sub(1);

                        if end == cur {
                            // we already know `cur` should be removed, so pop it.
                            // this also means we're done since there are no more
                            // element to visit.
                            self.len -= 1;
                            core::ptr::drop_in_place(cur);
                            return;
                        }

                        if f(&mut *end) {
                            break;
                        }

                        // decrement len before dropping so if the drop panics, we don't
                        // end up with a double drop.
                        self.len -= 1;

                        core::ptr::drop_in_place(end);
                    }

                    // extract the element to be removed
                    let removed = core::ptr::read(cur);

                    // replace with an element that will be retained
                    core::ptr::copy_nonoverlapping(end, cur, 1);

                    // decrement len now in case drop panics, so
                    // we don't end up with a double drop.
                    self.len -= 1;

                    drop(removed);
                }

                // if we did (the equivalent of) `swap_remove`, we know that the
                // new element at `cur` should be retained, so we can increment
                // `cur` unconditionally.
                cur = cur.add(1);
            }
        }
    }

    pub fn dedup_by_key<F, K>(&mut self, mut key: F)
    where
        F: FnMut(&mut T) -> K,
        K: PartialEq,
    {
        self.dedup_by(|a, b| key(a) == key(b));
    }

    pub fn dedup_by<F>(&mut self, mut same_bucket: F)
    where
        F: FnMut(&mut T, &mut T) -> bool,
    {
        let len = self.len();
        if len <= 1 {
            return;
        }

        let mut first_duplicate_idx: usize = 1;
        let start = self.as_mut_ptr();
        while first_duplicate_idx != len {
            let found_duplicate = unsafe {
                let prev = start.add(first_duplicate_idx.wrapping_sub(1));
                let current = start.add(first_duplicate_idx);
                same_bucket(&mut *current, &mut *prev)
            };
            if found_duplicate {
                break;
            }
            first_duplicate_idx += 1;
        }

        if first_duplicate_idx == len {
            return;
        }

        struct FillGapOnDrop<'a, T, A: Allocator> {
            read: usize,
            write: usize,
            vec: &'a mut Vec<T, A>,
        }

        impl<'a, T, A: Allocator> Drop for FillGapOnDrop<'a, T, A> {
            fn drop(&mut self) {
                unsafe {
                    let ptr = self.vec.as_mut_ptr();
                    let len = self.vec.len;

                    let items_left = len.wrapping_sub(self.read);
                    let dropped_ptr = ptr.add(self.write);
                    let valid_ptr = ptr.add(self.read);

                    core::ptr::copy(valid_ptr, dropped_ptr, items_left);

                    let dropped = self.read.wrapping_sub(self.write);

                    self.vec.set_len(len - dropped);
                }
            }
        }

        let mut gap = FillGapOnDrop {
            read: first_duplicate_idx + 1,
            write: first_duplicate_idx,
            vec: self,
        };
        unsafe {
            core::ptr::drop_in_place(start.add(first_duplicate_idx));
        }

        unsafe {
            while gap.read < len {
                let read_ptr = start.add(gap.read);
                let prev_ptr = start.add(gap.write.wrapping_sub(1));

                let found_duplicate = same_bucket(&mut *read_ptr, &mut *prev_ptr);
                if found_duplicate {
                    gap.read += 1;
                    core::ptr::drop_in_place(read_ptr);
                } else {
                    let write_ptr = start.add(gap.write);
                    core::ptr::copy_nonoverlapping(read_ptr, write_ptr, 1);
                    gap.write += 1;
                    gap.read += 1;
                }
            }

            gap.vec.set_len(gap.write);
            core::mem::forget(gap);
        }
    }

    pub fn push(&mut self, value: T) {
        let len = self.len();
        if len == self.raw.capacity() {
            self.raw.reserve_for_push(len);
        }
        unsafe {
            let end = self.as_mut_ptr().add(len);
            core::ptr::write(end, value);
            self.len += 1;
        }
    }

    pub fn push_within_capacity(&mut self, value: T) -> Result<(), T> {
        if self.len == self.raw.capacity() {
            return Err(value);
        }
        unsafe {
            let end = self.as_mut_ptr().add(self.len);
            core::ptr::write(end, value);
            self.len += 1;
        }
        Ok(())
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            None
        } else {
            unsafe {
                self.len -= 1;
                crate::assume(self.len < self.capacity());
                Some(core::ptr::read(self.as_ptr().add(self.len)))
            }
        }
    }

    pub fn pop_if<F>(&mut self, predicate: F) -> Option<T>
    where
        F: FnOnce(&mut T) -> bool,
    {
        if self.len == 0 {
            return None;
        }
        unsafe {
            crate::assume(self.len < self.capacity());
            let end = self.as_mut_ptr().add(self.len.wrapping_sub(1));
            if predicate(&mut *end) {
                self.len -= 1;
                Some(core::ptr::read(end))
            } else {
                None
            }
        }
    }

    pub fn append(&mut self, other: &mut Self) {
        unsafe {
            self.append_elements(other.as_slice() as _);
            other.set_len(0);
        }
    }

    unsafe fn append_elements(&mut self, other: *const [T]) {
        let count = other.len();
        self.reserve(count);
        let len = self.len();
        unsafe {
            core::ptr::copy_nonoverlapping(other as *const T, self.as_mut_ptr().add(len), count)
        };
        self.len += count;
    }

    pub fn drain<R>(&mut self, range: R) -> Drain<'_, T, A>
    where
        R: core::ops::RangeBounds<usize>,
    {
        let len = self.len();
        let core::ops::Range { start, end } = crate::range(range, len);

        unsafe {
            self.set_len(start);
            let range_slice = core::slice::from_raw_parts(self.as_ptr().add(start), end - start);
            Drain {
                tail_start: end,
                tail_len: len - end,
                iter: range_slice.iter(),
                vec: NonNull::from(self),
            }
        }
    }

    pub fn clear(&mut self) {
        let elems: *mut [T] = self.as_mut_slice();

        unsafe {
            self.len = 0;
            core::ptr::drop_in_place(elems);
        }
    }

    pub const fn len(&self) -> usize {
        let len = self.len;

        unsafe {
            crate::assume(len <= (isize::MAX as usize) / core::mem::size_of::<T>());
        }

        len
    }

    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn split_off(&mut self, at: usize) -> Self
    where
        A: Clone,
    {
        self.split_off_in(at, self.allocator().clone())
    }

    pub fn split_off_in(&mut self, at: usize, new_alloc: A) -> Self {
        #[cold]
        fn assert_failed(at: usize, len: usize) -> ! {
            panic!("`at` split index (is {at}) should be <= len (is {len})");
        }

        if at > self.len() {
            assert_failed(at, self.len());
        }

        let other_len = self.len - at;
        let mut other = Vec::with_capacity_in(other_len, new_alloc);

        unsafe {
            self.set_len(at);
            other.set_len(other_len);
            core::ptr::copy_nonoverlapping(self.as_ptr().add(at), other.as_mut_ptr(), other.len());
        }
        other
    }

    pub fn resize_with<F>(&mut self, new_len: usize, f: F)
    where
        F: FnMut() -> T,
    {
        let len = self.len();
        if new_len > len {
            let cnt = new_len - len;
            unsafe {
                self.extend_trusted(cnt, core::iter::repeat_with(f).take(cnt));
            }
        } else {
            self.truncate(new_len);
        }
    }

    pub fn leak<'a>(self) -> &'a mut [T]
    where
        A: 'a,
    {
        let mut this = ManuallyDrop::new(self);
        unsafe { core::slice::from_raw_parts_mut(this.as_mut_ptr(), this.len) }
    }

    pub fn spare_capacity_mut(&mut self) -> &mut [MaybeUninit<T>] {
        unsafe {
            core::slice::from_raw_parts_mut(
                self.as_mut_ptr().add(self.len) as *mut MaybeUninit<T>,
                self.raw.capacity() - self.len,
            )
        }
    }

    pub fn split_at_spare_mut(&mut self) -> (&mut [T], &mut [MaybeUninit<T>]) {
        let (init, spare, _) = unsafe { self.split_at_spare_mut_with_len() };
        (init, spare)
    }

    unsafe fn split_at_spare_mut_with_len(
        &mut self,
    ) -> (&mut [T], &mut [MaybeUninit<T>], &mut usize) {
        let ptr = self.as_mut_ptr();
        let spare_ptr = unsafe { ptr.add(self.len) };
        let spare_ptr = spare_ptr.cast::<MaybeUninit<T>>();
        let spare_len = self.raw.capacity() - self.len;

        unsafe {
            let initialized = core::slice::from_raw_parts_mut(ptr, self.len);
            let spare = core::slice::from_raw_parts_mut(spare_ptr, spare_len);

            (initialized, spare, &mut self.len)
        }
    }

    unsafe fn extend_trusted(&mut self, len: usize, iterator: impl Iterator<Item = T>) {
        self.reserve(len);
        unsafe {
            let ptr = self.as_mut_ptr();
            let mut local_len = SetLenOnDrop::new(&mut self.len);
            iterator.for_each(move |elem| {
                core::ptr::write(ptr.add(local_len.current_len()), elem);
                local_len.increment_len(1);
            });
        }
    }

    pub fn splice<R, I>(&mut self, range: R, replace_with: I) -> Splice<'_, I::IntoIter, A>
    where
        R: core::ops::RangeBounds<usize>,
        I: IntoIterator<Item = T>,
    {
        self.drain(range).replace_with(replace_with)
    }

    pub fn extract_if<F, R>(&mut self, range: R, filter: F) -> ExtractIf<'_, T, F, A>
    where
        F: FnMut(&mut T) -> bool,
        R: core::ops::RangeBounds<usize>,
    {
        ExtractIf::new(self, filter, range)
    }

    unsafe fn insert_iter<I>(&mut self, idx: usize, iter: I)
    where
        I: IntoIterator<Item = T>,
    {
        let old_len = self.len();
        self.append_iter(iter);
        if idx != old_len {
            self.as_mut_slice()[idx..].rotate_left(old_len - idx);
        }
    }

    fn append_iter<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = T>,
    {
        struct UpdateLenOnDrop<'a, T, A: Allocator> {
            vec: &'a mut Vec<T, A>,
            len: usize,
        }

        impl<'a, T, A: Allocator> Drop for UpdateLenOnDrop<'a, T, A> {
            fn drop(&mut self) {
                unsafe {
                    self.vec.set_len(self.len);
                }
            }
        }

        let mut iter = iter.into_iter();
        let len = self.len();
        let mut this = UpdateLenOnDrop { vec: self, len };
        this.vec.reserve(iter.size_hint().0);
        unsafe {
            let mut cap = this.vec.capacity();
            let mut ptr = this.vec.as_mut_ptr();
            loop {
                while this.len != cap {
                    let Some(item) = iter.next() else {
                        return;
                    };
                    core::ptr::write(ptr.add(this.len), item);
                    this.len += 1;
                }
                this.vec.reserve(Ord::max(this.len, 1));
                cap = this.vec.capacity();
                ptr = this.vec.as_mut_ptr();
            }
        }
    }
}

impl<T: Clone, A: Allocator> Vec<T, A> {
    pub fn resize(&mut self, new_len: usize, value: T) {
        let len = self.len();

        if new_len > len {
            self.extend_with(new_len - len, value);
        } else {
            self.truncate(new_len);
        }
    }

    pub fn extend_from_slice(&mut self, other: &[T]) {
        if is_copy::<T>() {
            unsafe {
                self.extend_from_slice_copied(other);
            }
        } else {
            self.extend_from_slice_cloned(other);
        }
    }

    pub fn extend_from_within<R>(&mut self, src: R)
    where
        R: core::ops::RangeBounds<usize>,
    {
        let range = crate::range(src, self.len);

        if is_copy::<T>() {
            unsafe {
                self.extend_from_within_copied(range);
            }
        } else {
            self.extend_from_within_cloned(range);
        }
    }

    fn extend_with(&mut self, n: usize, value: T) {
        self.reserve(n);

        unsafe {
            let mut ptr = self.as_mut_ptr().add(self.len());
            let mut local_len = SetLenOnDrop::new(&mut self.len);

            for _ in 1..n {
                core::ptr::write(ptr, value.clone());
                ptr = ptr.add(1);
                local_len.increment_len(1);
            }

            if n > 0 {
                core::ptr::write(ptr, value);
                local_len.increment_len(1);
            }
        }
    }

    unsafe fn extend_from_slice_copied(&mut self, other: &[T]) {
        let len = self.len();
        let additional = other.len();
        self.reserve(additional);
        unsafe {
            let ptr = self.as_mut_ptr().add(len);
            core::ptr::copy_nonoverlapping(other.as_ptr(), ptr, additional);
            self.set_len(len + additional);
        }
    }

    fn extend_from_slice_cloned(&mut self, other: &[T]) {
        self.reserve(other.len());

        unsafe {
            let mut ptr = self.as_mut_ptr().add(self.len());
            let mut local_len = SetLenOnDrop::new(&mut self.len);

            for elem in other {
                core::ptr::write(ptr, elem.clone());
                ptr = ptr.add(1);
                local_len.increment_len(1);
            }
        }
    }

    unsafe fn extend_from_within_copied(&mut self, range: core::ops::Range<usize>) {
        let len = self.len;
        let additional = range.len();
        self.reserve(additional);
        unsafe {
            let src_ptr = self.as_ptr().add(range.start);
            let dst_ptr = self.as_mut_ptr().add(len);
            core::ptr::copy_nonoverlapping(src_ptr, dst_ptr, additional);
            self.set_len(len + additional);
        }
    }

    fn extend_from_within_cloned(&mut self, range: core::ops::Range<usize>) {
        let additional = range.len();
        self.reserve(additional);

        unsafe {
            let src_ptr = self.as_ptr().add(range.start);
            let dst_ptr = self.as_mut_ptr().add(self.len);
            let mut local_len = SetLenOnDrop::new(&mut self.len);
            for idx in 0..additional {
                core::ptr::write(dst_ptr.add(idx), (*src_ptr.add(idx)).clone());
                local_len.increment_len(1);
            }
        }
    }
}

impl<T, A: Allocator, const N: usize> Vec<[T; N], A> {
    pub fn into_flattened(self) -> Vec<T, A> {
        let (ptr, len, cap, alloc) = self.into_raw_parts_with_alloc();
        let (new_len, new_cap) = if core::mem::size_of::<T>() == 0 {
            (len.checked_mul(N).expect("vec len overflow"), usize::MAX)
        } else {
            unsafe { (len.unchecked_mul(N), cap.unchecked_mul(N)) }
        };

        unsafe { Vec::from_raw_parts_in(ptr.cast(), new_len, new_cap, alloc) }
    }
}

impl<T: PartialEq, A: Allocator> Vec<T, A> {
    pub fn dedup(&mut self) {
        self.dedup_by(|a, b| a == b)
    }
}

struct SetLenOnDrop<'a> {
    len: &'a mut usize,
    local_len: usize,
}

impl<'a> SetLenOnDrop<'a> {
    fn new(len: &'a mut usize) -> Self {
        let local_len = *len;
        Self { len, local_len }
    }

    fn current_len(&self) -> usize {
        self.local_len
    }

    fn increment_len(&mut self, cnt: usize) {
        self.local_len += cnt;
    }

    fn decrement_len(&mut self, cnt: usize) {
        self.local_len -= cnt;
    }
}

impl<'a> Drop for SetLenOnDrop<'a> {
    fn drop(&mut self) {
        *self.len = self.local_len;
    }
}

impl<T: core::fmt::Debug, A: Allocator> core::fmt::Debug for Drain<'_, T, A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.debug_tuple("Drain").field(&self.iter.as_slice()).finish()
    }
}

impl<'a, T, A: Allocator> Drain<'a, T, A> {
    pub fn as_slice(&self) -> &[T] {
        self.iter.as_slice()
    }

    pub fn allocator(&self) -> &A {
        unsafe { self.vec.as_ref().allocator() }
    }

    pub fn keep_rest(self) {
        let mut this = ManuallyDrop::new(self);

        unsafe {
            let source_vec = this.vec.as_mut();

            let start = source_vec.len();
            let tail = this.tail_start;

            let unyielded_len = this.iter.len();
            let unyielded_ptr = this.iter.as_slice().as_ptr();

            if core::mem::size_of::<T>() != 0 {
                let start_ptr = source_vec.as_mut_ptr().add(start);

                if unyielded_ptr != start_ptr {
                    let src = unyielded_ptr;
                    let dst = start_ptr;

                    core::ptr::copy(src, dst, unyielded_len);
                }

                if tail != (start + unyielded_len) {
                    let src = source_vec.as_ptr().add(tail);
                    let dst = start_ptr.add(unyielded_len);
                    core::ptr::copy(src, dst, this.tail_len);
                }
            }

            source_vec.set_len(start + unyielded_len + this.tail_len);
        }
    }

    pub fn replace_with<I: IntoIterator<Item = T>>(self, iter: I) -> Splice<'a, I::IntoIter, A> {
        Splice {
            drain: ManuallyDrop::new(self),
            replace_with: iter.into_iter(),
        }
    }

    unsafe fn fill<I: Iterator<Item = T>>(&mut self, replace_with: &mut I) -> bool {
        let vec = unsafe { self.vec.as_mut() };
        let range_start = vec.len;
        let range_end = self.tail_start;
        let range_slice = unsafe {
            core::slice::from_raw_parts_mut(
                vec.as_mut_ptr().add(range_start),
                range_end - range_start,
            )
        };

        for place in range_slice {
            if let Some(new_item) = replace_with.next() {
                unsafe {
                    core::ptr::write(place, new_item);
                }
                vec.len += 1;
            } else {
                return false;
            }
        }
        true
    }
}

impl<'a, T, A: Allocator> AsRef<[T]> for Drain<'a, T, A> {
    fn as_ref(&self) -> &[T] {
        self.as_slice()
    }
}

unsafe impl<T: Send, A: Allocator + Send> Send for Drain<'_, T, A> {}

unsafe impl<T: Sync, A: Allocator + Sync> Sync for Drain<'_, T, A> {}

impl<T, A: Allocator> Iterator for Drain<'_, T, A> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        self.iter
            .next()
            .map(|elem| unsafe { core::ptr::read(elem as *const _) })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.iter.size_hint()
    }
}

impl<T, A: Allocator> DoubleEndedIterator for Drain<'_, T, A> {
    fn next_back(&mut self) -> Option<T> {
        self.iter
            .next_back()
            .map(|elem| unsafe { core::ptr::read(elem as *const _) })
    }
}

impl<T, A: Allocator> ExactSizeIterator for Drain<'_, T, A> {}

impl<T, A: Allocator> core::iter::FusedIterator for Drain<'_, T, A> {}

impl<T, A: Allocator> Drop for Drain<'_, T, A> {
    fn drop(&mut self) {
        struct DropGuard<'r, 'a, T, A: Allocator>(&'r mut Drain<'a, T, A>);

        impl<'r, 'a, T, A: Allocator> Drop for DropGuard<'r, 'a, T, A> {
            fn drop(&mut self) {
                if self.0.tail_len > 0 {
                    unsafe {
                        let source_vec = self.0.vec.as_mut();
                        let start = source_vec.len();
                        let tail = self.0.tail_start;
                        if tail != start {
                            let src = source_vec.as_ptr().add(tail);
                            let dst = source_vec.as_mut_ptr().add(start);
                            core::ptr::copy(src, dst, self.0.tail_len);
                        }
                        source_vec.set_len(start + self.0.tail_len);
                    }
                }
            }
        }

        let iter = core::mem::take(&mut self.iter);
        let drop_len = iter.len();

        let mut vec = self.vec;

        if core::mem::size_of::<T>() == 0 {
            unsafe {
                let vec = vec.as_mut();
                let old_len = vec.len();
                vec.set_len(old_len + drop_len + self.tail_len);
                vec.truncate(old_len + self.tail_len);
            }

            return;
        }

        let _guard = DropGuard(self);

        if drop_len == 0 {
            return;
        }

        let drop_ptr = iter.as_slice().as_ptr();

        unsafe {
            let vec_ptr = vec.as_mut().as_mut_ptr();
            let drop_offset = drop_ptr.offset_from_unsigned(vec_ptr);
            let to_drop = core::ptr::slice_from_raw_parts_mut(vec_ptr.add(drop_offset), drop_len);
            core::ptr::drop_in_place(to_drop);
        }
    }
}

impl<'a, T, F, A: Allocator> ExtractIf<'a, T, F, A> {
    fn new<R>(vec: &'a mut Vec<T, A>, pred: F, range: R) -> Self
    where
        R: core::ops::RangeBounds<usize>,
    {
        let old_len = vec.len();
        let core::ops::Range { start, end } = crate::range(range, old_len);

        unsafe {
            vec.set_len(0);
        }
        Self {
            vec,
            idx: start,
            del: 0,
            end,
            old_len,
            pred,
        }
    }

    pub fn allocator(&self) -> &A {
        self.vec.allocator()
    }
}

impl<T, F, A: Allocator> Iterator for ExtractIf<'_, T, F, A>
where
    F: FnMut(&mut T) -> bool,
{
    type Item = T;

    fn next(&mut self) -> Option<T> {
        unsafe {
            while self.idx < self.end {
                let i = self.idx;
                let v = core::slice::from_raw_parts_mut(self.vec.as_mut_ptr(), self.old_len);
                let drained = (self.pred)(&mut v[i]);
                self.idx += 1;
                if drained {
                    self.del += 1;
                    return Some(core::ptr::read(&v[i]));
                } else if self.del > 0 {
                    let del = self.del;
                    let src: *const T = &v[i];
                    let dst: *mut T = &mut v[i - del];
                    core::ptr::copy_nonoverlapping(src, dst, 1);
                }
            }
            None
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.end - self.idx))
    }
}

impl<T, F, A: Allocator> Drop for ExtractIf<'_, T, F, A> {
    fn drop(&mut self) {
        unsafe {
            if self.idx < self.old_len && self.del > 0 {
                let ptr = self.vec.as_mut_ptr();
                let src = ptr.add(self.idx);
                let dst = src.sub(self.del);
                let tail_len = self.old_len - self.idx;
                src.copy_to(dst, tail_len);
            }
            self.vec.set_len(self.old_len - self.del);
        }
    }
}

impl<T, F, A> core::fmt::Debug for ExtractIf<'_, T, F, A>
where
    T: core::fmt::Debug,
    A: Allocator,
{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let peek = if self.idx < self.end {
            self.vec.get(self.idx)
        } else {
            None
        };
        f.debug_struct("ExtractIf")
            .field("peek", &peek)
            .finish_non_exhaustive()
    }
}

impl<I: Iterator, A: Allocator> Iterator for Splice<'_, I, A> {
    type Item = I::Item;

    fn next(&mut self) -> Option<Self::Item> {
        self.drain.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.drain.size_hint()
    }
}

impl<I: Iterator, A: Allocator> DoubleEndedIterator for Splice<'_, I, A> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.drain.next_back()
    }
}

impl<I: Iterator, A: Allocator> ExactSizeIterator for Splice<'_, I, A> {}

impl<I: Iterator, A: Allocator> Drop for Splice<'_, I, A> {
    fn drop(&mut self) {
        unsafe {
            let mut drain = ManuallyDrop::take(&mut self.drain);

            drain.by_ref().for_each(drop);

            drain.iter = (&[]).iter();

            if drain.tail_len == 0 {
                drain.vec.as_mut().append_iter(self.replace_with.by_ref());
                return;
            }

            if !drain.fill(&mut self.replace_with) {
                return;
            }

            let insert_at = drain.tail_start + drain.tail_len;
            let vec = drain.vec.as_mut();
            drop(drain);
            vec.insert_iter(insert_at, self.replace_with.by_ref());
        }
    }
}

impl<T: core::fmt::Debug, A: Allocator> core::fmt::Debug for IntoIter<T, A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.debug_tuple("IntoIter").field(&self.as_slice()).finish()
    }
}

impl<T, A: Allocator> IntoIter<T, A> {
    pub fn as_slice(&self) -> &[T] {
        unsafe { core::slice::from_raw_parts(self.ptr.as_ptr(), self.len()) }
    }

    pub fn as_mut_slice(&mut self) -> &mut [T] {
        unsafe { &mut *self.as_raw_mut_slice() }
    }

    pub fn allocator(&self) -> &A {
        &self.alloc
    }

    fn as_raw_mut_slice(&mut self) -> *mut [T] {
        core::ptr::slice_from_raw_parts_mut(self.ptr.as_ptr(), self.len())
    }

    /*
    fn forget_allocation_drop_remaining(&mut self) {
        let remaining = self.as_raw_mut_slice();
        self.cap = 0;
        self.buf = RawVec::<T, A>::new().non_null();
        self.ptr = self.buf;
        self.end = self.buf.as_ptr();
        unsafe { core::ptr::drop_in_place(remaining) }
    }

    fn forget_remaining_elements(&mut self) {
        self.end = self.ptr.as_ptr();
    }
    */
}

impl<T, A: Allocator> AsRef<[T]> for IntoIter<T, A> {
    fn as_ref(&self) -> &[T] {
        self.as_slice()
    }
}

unsafe impl<T: Send, A: Allocator + Send> Send for IntoIter<T, A> {}

unsafe impl<T: Sync, A: Allocator + Sync> Sync for IntoIter<T, A> {}

impl<T, A: Allocator> Iterator for IntoIter<T, A> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        let ptr = if core::mem::size_of::<T>() == 0 {
            if self.ptr.as_ptr() == self.end as *mut T {
                return None;
            }

            self.end = self.end.wrapping_byte_sub(1);
            self.ptr
        } else {
            if self.ptr == unsafe { NonNull::new_unchecked(self.end as *mut _) } {
                return None;
            }
            let old = self.ptr;
            self.ptr = unsafe { old.add(1) };
            old
        };
        Some(unsafe { ptr.read() })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let exact = if core::mem::size_of::<T>() == 0 {
            self.end.addr().wrapping_sub(self.ptr.as_ptr().addr())
        } else {
            unsafe { NonNull::new_unchecked(self.end as *mut _).offset_from_unsigned(self.ptr) }
        };
        (exact, Some(exact))
    }

    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        let step_size = self.len().min(n);
        let to_drop = core::ptr::slice_from_raw_parts_mut(self.ptr.as_ptr(), step_size);
        if core::mem::size_of::<T>() == 0 {
            self.end = self.end.wrapping_byte_sub(step_size);
        } else {
            self.ptr = unsafe { self.ptr.add(step_size) };
        }

        unsafe {
            core::ptr::drop_in_place(to_drop);
        }

        if n == step_size { self.next() } else { None }
    }

    fn count(self) -> usize {
        self.len()
    }

    fn last(mut self) -> Option<T> {
        self.next_back()
    }

    fn fold<B, F>(mut self, mut accum: B, mut f: F) -> B
    where
        F: FnMut(B, Self::Item) -> B,
    {
        if core::mem::size_of::<T>() == 0 {
            while self.ptr.as_ptr() != self.end.cast_mut() {
                let tmp = unsafe { self.ptr.read() };
                self.end = self.end.wrapping_byte_sub(1);
                accum = f(accum, tmp);
            }
        } else {
            while self.ptr != unsafe { NonNull::new_unchecked(self.end as *mut _) } {
                let tmp = unsafe { self.ptr.read() };
                self.ptr = unsafe { self.ptr.add(1) };
                accum = f(accum, tmp);
            }
        }
        accum
    }
}

impl<T, A: Allocator> DoubleEndedIterator for IntoIter<T, A> {
    fn next_back(&mut self) -> Option<T> {
        if core::mem::size_of::<T>() == 0 {
            if self.ptr.as_ptr() == self.end as *mut _ {
                return None;
            }
            self.end = self.end.wrapping_byte_sub(1);
            Some(unsafe { core::ptr::read(self.ptr.as_ptr()) })
        } else {
            if self.ptr == unsafe { NonNull::new_unchecked(self.end as *mut _) } {
                return None;
            }
            unsafe {
                self.end = self.end.sub(1);
                Some(core::ptr::read(self.end))
            }
        }
    }

    fn nth_back(&mut self, n: usize) -> Option<Self::Item> {
        let step_size = self.len().min(n);
        if core::mem::size_of::<T>() == 0 {
            self.end = self.end.wrapping_byte_sub(step_size);
        } else {
            self.end = unsafe { self.end.sub(step_size) };
        }
        let to_drop = core::ptr::slice_from_raw_parts_mut(self.end as *mut T, step_size);
        unsafe { core::ptr::drop_in_place(to_drop) };
        if n == step_size {
            self.next_back()
        } else {
            None
        }
    }
}

impl<T, A: Allocator> ExactSizeIterator for IntoIter<T, A> {}

impl<T, A: Allocator> core::iter::FusedIterator for IntoIter<T, A> {}

impl<T, A: Allocator + Default> Default for IntoIter<T, A> {
    fn default() -> Self {
        Vec::<T, A>::new().into_iter()
    }
}

impl<T: Clone, A: Allocator + Clone> Clone for IntoIter<T, A> {
    fn clone(&self) -> Self {
        Vec::from_in(self.as_slice(), self.allocator().clone()).into_iter()
    }
}

impl<T, A: Allocator> Drop for IntoIter<T, A> {
    fn drop(&mut self) {
        struct DropGuard<'a, T, A: Allocator>(&'a mut IntoIter<T, A>);

        impl<T, A: Allocator> Drop for DropGuard<'_, T, A> {
            fn drop(&mut self) {
                unsafe {
                    let alloc = ManuallyDrop::take(&mut self.0.alloc);
                    let _ = RawVec::from_parts_in(self.0.buf, self.0.cap, alloc);
                }
            }
        }

        let guard = DropGuard(self);

        unsafe {
            core::ptr::drop_in_place(guard.0.as_raw_mut_slice());
        }
    }
}

impl<T, A: Allocator> core::ops::Deref for Vec<T, A> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T, A: Allocator> core::ops::DerefMut for Vec<T, A> {
    fn deref_mut(&mut self) -> &mut [T] {
        self.as_mut_slice()
    }
}

impl<T, A: Allocator> core::borrow::Borrow<[T]> for Vec<T, A> {
    fn borrow(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T, A: Allocator> core::borrow::BorrowMut<[T]> for Vec<T, A> {
    fn borrow_mut(&mut self) -> &mut [T] {
        self.as_mut_slice()
    }
}

impl<T, A: Allocator> AsRef<Vec<T, A>> for Vec<T, A> {
    fn as_ref(&self) -> &Vec<T, A> {
        self
    }
}

impl<T, A: Allocator> AsMut<Vec<T, A>> for Vec<T, A> {
    fn as_mut(&mut self) -> &mut Vec<T, A> {
        self
    }
}

impl<T, A: Allocator> AsRef<[T]> for Vec<T, A> {
    fn as_ref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T, A: Allocator> AsMut<[T]> for Vec<T, A> {
    fn as_mut(&mut self) -> &mut [T] {
        self.as_mut_slice()
    }
}

impl<T: Clone, A: Allocator + Clone> Clone for Vec<T, A> {
    fn clone(&self) -> Self {
        let len = self.len();
        let mut vec = Self::with_capacity_in(len, self.allocator().clone());
        if is_copy::<T>() {
            unsafe {
                core::ptr::copy_nonoverlapping(self.as_ptr(), vec.as_mut_ptr(), len);
                vec.set_len(len);
            }
        } else {
            unsafe {
                let dst = vec.as_mut_ptr();
                let src = self.as_ptr();
                let mut local_len = SetLenOnDrop::new(&mut vec.len);
                while local_len.current_len() != len {
                    core::ptr::write(
                        dst.add(local_len.current_len()),
                        (*src.add(local_len.current_len())).clone(),
                    );
                    local_len.increment_len(1);
                }
            }
        }
        vec
    }

    fn clone_from(&mut self, other: &Self) {
        if is_copy::<T>() {
            let new_len = other.len();
            unsafe {
                if self.capacity() < new_len {
                    self.set_len(0);
                    self.reserve(new_len);
                }
                core::ptr::copy_nonoverlapping(other.as_ptr(), self.as_mut_ptr(), new_len);
                self.set_len(new_len);
            }
        } else {
            let new_len = other.len();
            let old_len = self.len();
            if self.capacity() < new_len {
                self.reserve(new_len - old_len);
            }
            unsafe {
                let dst = self.as_mut_ptr();
                let src = other.as_ptr();
                if new_len >= old_len {
                    for idx in 0..old_len {
                        (*dst.add(idx)).clone_from(&*src.add(idx));
                    }
                    let mut local_len = SetLenOnDrop::new(&mut self.len);
                    while local_len.current_len() < new_len {
                        core::ptr::write(
                            dst.add(local_len.current_len()),
                            (*src.add(local_len.current_len())).clone(),
                        );
                        local_len.increment_len(1);
                    }
                } else {
                    for idx in 0..new_len {
                        (*dst.add(idx)).clone_from(&*src.add(idx));
                    }
                    let mut local_len = SetLenOnDrop::new(&mut self.len);
                    while local_len.current_len() > new_len {
                        core::ptr::drop_in_place(dst.add(local_len.current_len() - 1));
                        local_len.decrement_len(1);
                    }
                }
            }
        }
    }
}

impl<T: core::fmt::Debug, A: Allocator> core::fmt::Debug for Vec<T, A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        core::fmt::Debug::fmt(&**self, f)
    }
}

impl<T, A: Allocator + Default> Default for Vec<T, A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, A: Allocator> Drop for Vec<T, A> {
    fn drop(&mut self) {
        unsafe {
            core::ptr::drop_in_place(core::ptr::slice_from_raw_parts_mut(
                self.as_mut_ptr(),
                self.len,
            ));
        }
    }
}

impl<'a, T, A> Extend<&'a T> for Vec<T, A>
where
    T: Copy + 'a,
    A: Allocator,
{
    fn extend<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = &'a T>,
    {
        let iter = iter.into_iter();
        if let Some(slice) = try_iter_as_slice(&iter) {
            self.extend_from_slice(slice);
        } else {
            self.append_iter(iter.copied());
        }
    }
}

impl<T, A: Allocator> Extend<T> for Vec<T, A> {
    fn extend<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = T>,
    {
        self.append_iter(iter);
    }
}

impl<T, A: Allocator, const N: usize> FromIn<[T; N]> for Vec<T, A> {
    type Alloc = A;

    fn from_in(array: [T; N], alloc: A) -> Self {
        let mut vec = Vec::with_capacity_in(N, alloc);
        unsafe {
            core::ptr::copy_nonoverlapping(array.as_ptr(), vec.as_mut_ptr(), N);
            vec.set_len(N);
            core::mem::forget(array);
        }
        vec
    }
}

impl<T, A: Allocator + Default, const N: usize> From<[T; N]> for Vec<T, A> {
    fn from(array: [T; N]) -> Self {
        Self::from_in(array, A::default())
    }
}

impl<T: Clone, A: Allocator, const N: usize> FromIn<&[T; N]> for Vec<T, A> {
    type Alloc = A;

    fn from_in(array: &[T; N], alloc: A) -> Self {
        let mut vec = Vec::with_capacity_in(N, alloc);
        if is_copy::<T>() {
            unsafe {
                core::ptr::copy_nonoverlapping(array.as_ptr(), vec.as_mut_ptr(), N);
                vec.set_len(N);
            }
        } else {
            let src = array.as_ptr();
            let dst = vec.as_mut_ptr();
            let mut local_len = SetLenOnDrop::new(&mut vec.len);
            unsafe {
                while local_len.current_len() != N {
                    core::ptr::write(
                        dst.add(local_len.current_len()),
                        (*src.add(local_len.current_len())).clone(),
                    );
                    local_len.increment_len(1);
                }
            }
        }
        vec
    }
}

impl<T: Clone, A: Allocator + Default, const N: usize> From<&[T; N]> for Vec<T, A> {
    fn from(array: &[T; N]) -> Self {
        Self::from_in(array, A::default())
    }
}

impl<T: Clone, A: Allocator, const N: usize> FromIn<&mut [T; N]> for Vec<T, A> {
    type Alloc = A;

    fn from_in(array: &mut [T; N], alloc: A) -> Self {
        Self::from_in(array as &[T; N], alloc)
    }
}

impl<T: Clone, A: Allocator + Default, const N: usize> From<&mut [T; N]> for Vec<T, A> {
    fn from(array: &mut [T; N]) -> Self {
        Self::from_in(array, A::default())
    }
}

impl<T: Clone, A: Allocator> FromIn<&[T]> for Vec<T, A> {
    type Alloc = A;

    fn from_in(slice: &[T], alloc: A) -> Self {
        let len = slice.len();
        let mut vec = Vec::with_capacity_in(len, alloc);
        if is_copy::<T>() {
            unsafe {
                core::ptr::copy_nonoverlapping(slice.as_ptr(), vec.as_mut_ptr(), len);
                vec.set_len(len);
            }
        } else {
            let src = slice.as_ptr();
            let dst = vec.as_mut_ptr();
            let mut local_len = SetLenOnDrop::new(&mut vec.len);
            unsafe {
                while local_len.current_len() != len {
                    core::ptr::write(
                        dst.add(local_len.current_len()),
                        (*src.add(local_len.current_len())).clone(),
                    );
                    local_len.increment_len(1);
                }
            }
        }
        vec
    }
}

impl<T: Clone, A: Allocator + Default> From<&[T]> for Vec<T, A> {
    fn from(slice: &[T]) -> Self {
        Self::from_in(slice, A::default())
    }
}

impl<T: Clone, A: Allocator> FromIn<&mut [T]> for Vec<T, A> {
    type Alloc = A;

    fn from_in(slice: &mut [T], alloc: A) -> Self {
        Self::from_in(slice as &[T], alloc)
    }
}

impl<T: Clone, A: Allocator + Default> From<&mut [T]> for Vec<T, A> {
    fn from(slice: &mut [T]) -> Self {
        Self::from_in(slice, A::default())
    }
}

impl<A: Allocator> FromIn<&str> for Vec<u8, A> {
    type Alloc = A;

    fn from_in(s: &str, alloc: A) -> Self {
        Self::from_in(s.as_bytes(), alloc)
    }
}

impl<A: Allocator + Default> From<&str> for Vec<u8, A> {
    fn from(s: &str) -> Self {
        Self::from_in(s, A::default())
    }
}

impl<T, A: Allocator> From<Box<[T], A>> for Vec<T, A> {
    fn from(boxed: Box<[T], A>) -> Self {
        unsafe {
            let (raw, alloc) = Box::into_raw_with_allocator(boxed);
            let len = raw.len();
            Self::from_raw_parts_in(raw.cast(), len, len, alloc)
        }
    }
}

impl<T, A: Allocator> From<Vec<T, A>> for Box<[T], A> {
    fn from(vec: Vec<T, A>) -> Self {
        vec.into_boxed_slice()
    }
}

impl<T, A: Allocator> FromIteratorIn<T> for Vec<T, A> {
    type Alloc = A;

    fn from_iter_in<I>(iter: I, alloc: A) -> Self
    where
        I: IntoIterator<Item = T>,
    {
        let iter = iter.into_iter();
        let mut vec = Self::with_capacity_in(iter.size_hint().0, alloc);
        vec.append_iter(iter);
        vec
    }
}

impl<T, A: Allocator + Default> FromIterator<T> for Vec<T, A> {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = T>,
    {
        Self::from_iter_in(iter, A::default())
    }
}

impl<T: core::hash::Hash, A: Allocator> core::hash::Hash for Vec<T, A> {
    fn hash<H>(&self, state: &mut H)
    where
        H: core::hash::Hasher,
    {
        self.as_slice().hash(state);
    }
}

impl<T, I, A> core::ops::Index<I> for Vec<T, A>
where
    I: core::slice::SliceIndex<[T]>,
    A: Allocator,
{
    type Output = <I as core::slice::SliceIndex<[T]>>::Output;

    fn index(&self, index: I) -> &Self::Output {
        self.as_slice().index(index)
    }
}

impl<T, I, A> core::ops::IndexMut<I> for Vec<T, A>
where
    I: core::slice::SliceIndex<[T]>,
    A: Allocator,
{
    fn index_mut(&mut self, index: I) -> &mut Self::Output {
        self.as_mut_slice().index_mut(index)
    }
}

impl<'a, T, A: Allocator> IntoIterator for &'a Vec<T, A> {
    type IntoIter = core::slice::Iter<'a, T>;
    type Item = &'a T;

    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl<'a, T, A: Allocator> IntoIterator for &'a mut Vec<T, A> {
    type IntoIter = core::slice::IterMut<'a, T>;
    type Item = &'a mut T;

    fn into_iter(self) -> Self::IntoIter {
        self.as_mut_slice().iter_mut()
    }
}

impl<T, A: Allocator> IntoIterator for Vec<T, A> {
    type IntoIter = IntoIter<T, A>;
    type Item = T;

    fn into_iter(self) -> Self::IntoIter {
        unsafe {
            let this = ManuallyDrop::new(self);
            let alloc = ManuallyDrop::new(core::ptr::read(this.allocator()));
            let buf = this.raw.non_null();
            let begin = buf.as_ptr();
            let end = if core::mem::size_of::<T>() == 0 {
                begin.wrapping_byte_add(this.len())
            } else {
                begin.add(this.len()) as *const T
            };
            let cap = this.raw.capacity();
            IntoIter {
                buf,
                phantom: core::marker::PhantomData,
                cap,
                alloc,
                ptr: buf,
                end,
            }
        }
    }
}

impl<T, A: Allocator, const N: usize> TryFrom<Vec<T, A>> for [T; N] {
    type Error = Vec<T, A>;

    fn try_from(mut vec: Vec<T, A>) -> Result<[T; N], Vec<T, A>> {
        if vec.len() != N {
            return Err(vec);
        }
        let mut dst = ManuallyDrop::new(const { [const { MaybeUninit::<T>::uninit() }; N] });
        unsafe {
            core::ptr::copy_nonoverlapping(vec.as_ptr(), dst.as_mut_ptr().cast(), N);
            vec.set_len(0);
            Ok(core::ptr::read(
                (&*dst as *const [MaybeUninit<T>; N]).cast(),
            ))
        }
    }
}

impl<T, A: Allocator, const N: usize> TryFrom<Vec<T, A>> for Box<[T; N], A> {
    type Error = Vec<T, A>;

    fn try_from(mut vec: Vec<T, A>) -> Result<Box<[T; N], A>, Vec<T, A>> {
        if vec.len() != N {
            return Err(vec);
        }
        vec.shrink_to_fit();
        let (ptr, _, _, alloc) = vec.into_raw_parts_with_alloc();
        unsafe { Ok(Box::from_raw_in(ptr.cast(), alloc)) }
    }
}

#[cfg(feature = "std")]
impl<A: Allocator> std::io::Write for Vec<u8, A> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn write_vectored(&mut self, bufs: &[std::io::IoSlice]) -> std::io::Result<usize> {
        let len = bufs.iter().map(|b| b.len()).sum();
        self.reserve(len);
        for buf in bufs {
            self.extend_from_slice(buf);
        }
        Ok(len)
    }

    fn write_all(&mut self, buf: &[u8]) -> std::io::Result<()> {
        self.extend_from_slice(buf);
        Ok(())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<T, U, A1, A2> PartialEq<Vec<U, A2>> for Vec<T, A1>
where
    A1: Allocator,
    A2: Allocator,
    T: PartialEq<U>,
{
    fn eq(&self, other: &Vec<U, A2>) -> bool {
        PartialEq::eq(self.as_slice(), other.as_slice())
    }
}

impl<T, U, A, const N: usize> PartialEq<[U; N]> for Vec<T, A>
where
    A: Allocator,
    T: PartialEq<U>,
{
    fn eq(&self, other: &[U; N]) -> bool {
        PartialEq::eq(self.as_slice(), other.as_slice())
    }
}

impl<T, U, A, const N: usize> PartialEq<Vec<U, A>> for [T; N]
where
    A: Allocator,
    T: PartialEq<U>,
{
    fn eq(&self, other: &Vec<U, A>) -> bool {
        PartialEq::eq(self.as_slice(), other.as_slice())
    }
}

impl<T, U, A, const N: usize> PartialEq<&[U; N]> for Vec<T, A>
where
    A: Allocator,
    T: PartialEq<U>,
{
    fn eq(&self, other: &&[U; N]) -> bool {
        PartialEq::eq(self.as_slice(), other.as_slice())
    }
}

impl<T, U, A, const N: usize> PartialEq<Vec<U, A>> for &[T; N]
where
    A: Allocator,
    T: PartialEq<U>,
{
    fn eq(&self, other: &Vec<U, A>) -> bool {
        PartialEq::eq(self.as_slice(), other.as_slice())
    }
}

impl<T, U, A> PartialEq<[U]> for Vec<T, A>
where
    A: Allocator,
    T: PartialEq<U>,
{
    fn eq(&self, other: &[U]) -> bool {
        PartialEq::eq(self.as_slice(), other)
    }
}

impl<T, U, A> PartialEq<Vec<U, A>> for [T]
where
    A: Allocator,
    T: PartialEq<U>,
{
    fn eq(&self, other: &Vec<U, A>) -> bool {
        PartialEq::eq(self, other.as_slice())
    }
}

impl<T, U, A> PartialEq<&[U]> for Vec<T, A>
where
    A: Allocator,
    T: PartialEq<U>,
{
    fn eq(&self, other: &&[U]) -> bool {
        PartialEq::eq(self.as_slice(), *other)
    }
}

impl<T, U, A> PartialEq<Vec<U, A>> for &[T]
where
    A: Allocator,
    T: PartialEq<U>,
{
    fn eq(&self, other: &Vec<U, A>) -> bool {
        PartialEq::eq(*self, other.as_slice())
    }
}

impl<T, U, A> PartialEq<&mut [U]> for Vec<T, A>
where
    A: Allocator,
    T: PartialEq<U>,
{
    fn eq(&self, other: &&mut [U]) -> bool {
        PartialEq::eq(self.as_slice(), &**other)
    }
}

impl<T, U, A> PartialEq<Vec<U, A>> for &mut [T]
where
    A: Allocator,
    T: PartialEq<U>,
{
    fn eq(&self, other: &Vec<U, A>) -> bool {
        PartialEq::eq(&**self, other.as_slice())
    }
}

impl<T: Eq, A: Allocator> Eq for Vec<T, A> {}

impl<T: PartialOrd, A1: Allocator, A2: Allocator> PartialOrd<Vec<T, A2>> for Vec<T, A1> {
    fn partial_cmp(&self, other: &Vec<T, A2>) -> Option<core::cmp::Ordering> {
        PartialOrd::partial_cmp(self.as_slice(), other.as_slice())
    }
}

impl<T: Ord, A: Allocator> Ord for Vec<T, A> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        Ord::cmp(self.as_slice(), other.as_slice())
    }
}

#[cfg(feature = "serde")]
impl<T: serde::Serialize, A: Allocator> serde::Serialize for Vec<T, A> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.as_slice().serialize(serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de, T, A> serde::Deserialize<'de> for Vec<T, A>
where
    T: serde::Deserialize<'de>,
    A: Allocator + Default,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use core::marker::PhantomData;

        struct Visitor<T, A>(PhantomData<fn() -> (T, A)>);

        impl<'de, T, A> serde::de::Visitor<'de> for Visitor<T, A>
        where
            T: serde::Deserialize<'de>,
            A: Allocator + Default,
        {
            type Value = Vec<T, A>;

            fn expecting(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.write_str("a sequence of elements")
            }

            fn visit_seq<S>(self, mut seq: S) -> Result<Vec<T, A>, S::Error>
            where
                S: serde::de::SeqAccess<'de>,
            {
                let mut vec = Vec::<T, A>::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(value) = seq.next_element()? {
                    vec.push(value);
                }
                Ok(vec)
            }
        }

        deserializer.deserialize_seq(Visitor(PhantomData))
    }
}

unsafe impl<T: Send, A: Allocator + Send> Send for Vec<T, A> {}

unsafe impl<T: Sync, A: Allocator + Sync> Sync for Vec<T, A> {}
