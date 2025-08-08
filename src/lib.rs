#![allow(unexpected_cfgs)]
#![cfg_attr(feature = "nightly", feature(allocator_api, ptr_metadata))]

extern crate alloc as std_alloc;

#[cfg(feature = "nightly")]
extern crate alloc as alloc_api;

#[cfg(not(feature = "nightly"))]
extern crate allocator_api2 as alloc_api;

pub use alloc_api::alloc;

pub mod boxed;
pub mod clone;
pub mod collections;
pub mod convert;
pub mod iter;
pub mod raw_vec;
pub mod rc;
pub mod str;
pub mod string;
pub mod vec;

pub mod prelude {
    pub use crate::boxed::Box;
    pub use crate::convert::{FromIn, IntoIn, TryFromIn, TryIntoIn};
    pub use crate::iter::{CollectIn, FromIteratorIn};
    pub use crate::str::ParseIn;
    pub use crate::string::String;
    pub use crate::vec::Vec;
}

mod metadata;
mod reflect;

#[cfg(not(feature = "alloc"))]
mod try_reserve_error;

#[cfg(all(feature = "alloc", not(no_global_oom_handling)))]
#[inline(always)]
fn alloc_error(layout: alloc::Layout) -> ! {
    alloc::handle_alloc_error(layout)
}

#[cfg(any(not(feature = "alloc"), no_global_oom_handling))]
#[inline(always)]
fn alloc_error(layout: alloc::Layout) -> ! {
    panic!("memory allocation of {} bytes failed", layout.size());
}

#[track_caller]
#[inline(always)]
#[cfg(debug_assertions)]
const unsafe fn assume(v: bool) {
    if !v {
        unreachable!()
    }
}

#[track_caller]
#[inline(always)]
#[cfg(not(debug_assertions))]
const unsafe fn assume(v: bool) {
    if !v {
        unsafe {
            core::hint::unreachable_unchecked();
        }
    }
}

#[inline(always)]
fn range<R>(r: R, len: usize) -> core::ops::Range<usize>
where
    R: core::ops::RangeBounds<usize>,
{
    let start = match r.start_bound().cloned() {
        core::ops::Bound::Included(start) => start,
        core::ops::Bound::Excluded(start) => {
            if start == usize::MAX || start + 1 >= len {
                panic!("range out of bounds");
            } else {
                start + 1
            }
        }
        core::ops::Bound::Unbounded => 0,
    };
    let end = match r.end_bound().cloned() {
        core::ops::Bound::Included(end) => {
            if end >= len || end < start {
                panic!("range out of bounds");
            } else {
                end + 1
            }
        }
        core::ops::Bound::Excluded(end) => {
            if end > len || end <= start {
                panic!("range out of bounds");
            } else {
                end
            }
        }
        core::ops::Bound::Unbounded => len,
    };
    start..end
}

#[inline(always)]
fn is_dangling<T: ?Sized>(ptr: *const T) -> bool {
    (ptr.cast::<()>()).addr() == usize::MAX
}
