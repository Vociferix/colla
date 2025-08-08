use crate::alloc::{Allocator, Layout};
use crate::boxed::Box;
use crate::collections::TryReserveError;
use crate::convert::{FromIn, TryFromIn};
use crate::iter::FromIteratorIn;
use crate::str::FromStrIn;
use crate::vec::Vec;
use core::ptr::NonNull;
use core::str::Utf8Error;

pub struct String<
    #[cfg(not(feature = "alloc"))] A: Allocator,
    #[cfg(feature = "alloc")] A: Allocator = crate::alloc::Global,
>(Vec<u8, A>);

pub struct FromUtf8Error<
    #[cfg(not(feature = "alloc"))] A: Allocator,
    #[cfg(feature = "alloc")] A: Allocator = crate::alloc::Global,
> {
    error: Utf8Error,
    bytes: Vec<u8, A>,
}

pub struct Drain<
    'a,
    #[cfg(not(feature = "alloc"))] A: Allocator,
    #[cfg(feature = "alloc")] A: Allocator = crate::alloc::Global,
> {
    bytes: &'a mut Vec<u8, A>,
    orig_start: usize,
    orig_end: usize,
    start: usize,
    end: usize,
}

pub struct IntoChars<
    #[cfg(not(feature = "alloc"))] A: Allocator,
    #[cfg(feature = "alloc")] A: Allocator = crate::alloc::Global,
> {
    bytes: Vec<u8, A>,
    start: usize,
    end: usize,
}

#[derive(Debug)]
pub struct FromUtf16Error(());

impl<A: Allocator + Default> String<A> {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self(Vec::with_capacity(capacity))
    }

    pub fn try_with_capacity(capacity: usize) -> Result<Self, TryReserveError> {
        Ok(Self(Vec::try_with_capacity(capacity)?))
    }

    pub fn from_utf8_lossy(bytes: &[u8]) -> Self {
        Self::from_utf8_lossy_in(bytes, A::default())
    }

    pub fn from_utf16(v: &[u16]) -> Result<Self, FromUtf16Error> {
        Self::from_utf16_in(v, A::default())
    }

    pub fn from_utf16_lossy(v: &[u16]) -> Self {
        Self::from_utf16_lossy_in(v, A::default())
    }

    pub fn from_utf16le(v: &[u8]) -> Result<Self, FromUtf16Error> {
        Self::from_utf16le_in(v, A::default())
    }

    pub fn from_utf16le_lossy(v: &[u8]) -> Self {
        Self::from_utf16le_lossy_in(v, A::default())
    }

    pub fn from_utf16be(v: &[u8]) -> Result<Self, FromUtf16Error> {
        Self::from_utf16be_in(v, A::default())
    }

    pub fn from_utf16be_lossy(v: &[u8]) -> Self {
        Self::from_utf16be_lossy_in(v, A::default())
    }

    pub unsafe fn from_raw_parts(buf: *mut u8, length: usize, capacity: usize) -> Self {
        unsafe { Self::from_raw_parts_in(buf, length, capacity, A::default()) }
    }

    pub fn into_raw_parts(self) -> (*mut u8, usize, usize) {
        self.0.into_raw_parts()
    }
}

impl<A: Allocator> String<A> {
    pub const fn new_in(alloc: A) -> Self {
        Self(Vec::new_in(alloc))
    }

    pub fn with_capacity_in(capacity: usize, alloc: A) -> Self {
        Self(Vec::with_capacity_in(capacity, alloc))
    }

    pub fn try_with_capacity_in(capacity: usize, alloc: A) -> Result<Self, TryReserveError> {
        Ok(Self(Vec::try_with_capacity_in(capacity, alloc)?))
    }

    pub fn from_utf8(vec: Vec<u8, A>) -> Result<Self, FromUtf8Error<A>> {
        if let Err(err) = str::from_utf8(&vec) {
            Err(FromUtf8Error {
                error: err,
                bytes: vec,
            })
        } else {
            Ok(Self(vec))
        }
    }

    // TODO: Return a custom Cow?
    pub fn from_utf8_lossy_in(bytes: &[u8], alloc: A) -> Self {
        let len = bytes.len();
        let mut buf = Vec::with_capacity_in(bytes.len(), alloc);
        unsafe {
            let ptr = bytes.as_ptr();
            let mut pos = 0usize;
            while let Err(err) =
                str::from_utf8(core::slice::from_raw_parts(ptr.add(pos), len - pos))
            {
                buf.extend_from_slice(core::slice::from_raw_parts(ptr.add(pos), err.valid_up_to()));
                buf.extend_from_slice(&[0xef, 0xbf, 0xbd]);
                let Some(err_len) = err.error_len() else {
                    pos = len;
                    break;
                };
                pos += err.valid_up_to() + err_len;
            }
            buf.extend_from_slice(core::slice::from_raw_parts(ptr.add(pos), len - pos));
        }
        Self(buf)
    }

    fn from_utf16_impl<const SWAP: bool>(v: &[u16], alloc: A) -> Result<Self, FromUtf16Error> {
        let mut utf8 = Vec::with_capacity_in(v.len(), alloc);
        unsafe {
            let mut buf = [0u8; 4];
            let len = v.len();
            let ptr = v.as_ptr();
            let mut pos = 0usize;
            while pos < len {
                let w1 = *ptr.add(pos);
                let w1 = if SWAP { w1.swap_bytes() } else { w1 };
                if w1 < 0xd800 || w1 >= 0xe000 {
                    let ch = char::from_u32_unchecked(w1 as u32);
                    utf8.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                } else {
                    if w1 >= 0xdc00 {
                        return Err(FromUtf16Error(()));
                    }
                    pos += 1;
                    let w2 = *ptr.add(pos);
                    let w2 = if SWAP { w2.swap_bytes() } else { w2 };
                    if w2 < 0xdc00 || w2 >= 0xe000 {
                        return Err(FromUtf16Error(()));
                    }
                    let ch = (((w1 & 0x03ff) as u32) << 10) | ((w2 & 0x03ff) as u32);
                    let ch = char::from_u32_unchecked(ch);
                    utf8.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                }
                pos += 1;
            }
        }
        Ok(Self(utf8))
    }

    fn from_utf16_lossy_impl<const SWAP: bool>(v: &[u16], alloc: A) -> Self {
        let mut utf8 = Vec::with_capacity_in(v.len(), alloc);
        unsafe {
            let mut buf = [0u8; 4];
            let len = v.len();
            let ptr = v.as_ptr();
            let mut pos = 0usize;
            while pos < len {
                let w1 = *ptr.add(pos);
                let w1 = if SWAP { w1.swap_bytes() } else { w1 };
                if w1 < 0xd800 || w1 >= 0xe000 {
                    let ch = char::from_u32_unchecked(w1 as u32);
                    utf8.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                } else {
                    if w1 >= 0xdc00 {
                        utf8.extend_from_slice(&[0xef, 0xbf, 0xbd]);
                    } else {
                        pos += 1;
                        let w2 = *ptr.add(pos);
                        let w2 = if SWAP { w2.swap_bytes() } else { w2 };
                        if w2 < 0xdc00 || w2 >= 0xe000 {
                            utf8.extend_from_slice(&[0xef, 0xbf, 0xbd]);
                        } else {
                            let ch = (((w1 & 0x03ff) as u32) << 10) | ((w2 & 0x03ff) as u32);
                            let ch = char::from_u32_unchecked(ch);
                            utf8.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                    }
                }
                pos += 1;
            }
        }
        Self(utf8)
    }

    pub fn from_utf16_in(v: &[u16], alloc: A) -> Result<Self, FromUtf16Error> {
        Self::from_utf16_impl::<false>(v, alloc)
    }

    pub fn from_utf16_lossy_in(v: &[u16], alloc: A) -> Self {
        Self::from_utf16_lossy_impl::<false>(v, alloc)
    }

    pub fn from_utf16le_in(v: &[u8], alloc: A) -> Result<Self, FromUtf16Error> {
        let len = v.len();
        if len % 2 != 0 {
            return Err(FromUtf16Error(()));
        }
        unsafe {
            let v = core::slice::from_raw_parts(v.as_ptr().cast(), len / 2);
            const DO_SWAP: bool = cfg!(not(target_endian = "little"));
            Self::from_utf16_impl::<DO_SWAP>(v, alloc)
        }
    }

    pub fn from_utf16le_lossy_in(v: &[u8], alloc: A) -> Self {
        let len = v.len();
        unsafe {
            let v = core::slice::from_raw_parts(v.as_ptr().cast(), len / 2);
            const DO_SWAP: bool = cfg!(not(target_endian = "little"));
            let mut s = Self::from_utf16_lossy_impl::<DO_SWAP>(v, alloc);
            if len % 2 != 0 {
                s.0.extend_from_slice(&[0xef, 0xbf, 0xbd]);
            }
            s
        }
    }

    pub fn from_utf16be_in(v: &[u8], alloc: A) -> Result<Self, FromUtf16Error> {
        let len = v.len();
        if len % 2 != 0 {
            return Err(FromUtf16Error(()));
        }
        unsafe {
            let v = core::slice::from_raw_parts(v.as_ptr().cast(), len / 2);
            const DO_SWAP: bool = cfg!(not(target_endian = "big"));
            Self::from_utf16_impl::<DO_SWAP>(v, alloc)
        }
    }

    pub fn from_utf16be_lossy_in(v: &[u8], alloc: A) -> Self {
        let len = v.len();
        unsafe {
            let v = core::slice::from_raw_parts(v.as_ptr().cast(), len / 2);
            const DO_SWAP: bool = cfg!(not(target_endian = "big"));
            let mut s = Self::from_utf16_lossy_impl::<DO_SWAP>(v, alloc);
            if len % 2 != 0 {
                s.0.extend_from_slice(&[0xef, 0xbf, 0xbd]);
            }
            s
        }
    }

    pub unsafe fn from_raw_parts_in(
        buf: *mut u8,
        length: usize,
        capacity: usize,
        alloc: A,
    ) -> Self {
        unsafe { Self(Vec::from_raw_parts_in(buf, length, capacity, alloc)) }
    }

    pub fn into_raw_parts_with_alloc(self) -> (*mut u8, usize, usize, A) {
        self.0.into_raw_parts_with_alloc()
    }

    pub const unsafe fn from_utf8_unchecked(bytes: Vec<u8, A>) -> Self {
        Self(bytes)
    }

    pub fn into_bytes(self) -> Vec<u8, A> {
        self.0
    }

    pub fn as_str(&self) -> &str {
        unsafe { str::from_utf8_unchecked(self.0.as_slice()) }
    }

    pub fn as_mut_str(&mut self) -> &mut str {
        unsafe { str::from_utf8_unchecked_mut(self.0.as_mut_slice()) }
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }

    pub fn allocator(&self) -> &A {
        self.0.allocator()
    }

    pub fn push_str(&mut self, s: &str) {
        self.0.extend_from_slice(s.as_bytes());
    }

    pub fn extend_from_within<R>(&mut self, src: R)
    where
        R: core::ops::RangeBounds<usize>,
    {
        let core::ops::Range { start, end } = crate::range(src, self.0.len());
        if !self.as_str().is_char_boundary(start) {
            panic!("range does not begin on a character boundary");
        }
        if !self.as_str().is_char_boundary(end) {
            panic!("range does not end on a character boundary");
        }
        self.0.extend_from_within(start..end)
    }

    pub fn capacity(&self) -> usize {
        self.0.capacity()
    }

    pub fn reserve(&mut self, additional: usize) {
        self.0.reserve(additional);
    }

    pub fn reserve_exact(&mut self, additional: usize) {
        self.0.reserve_exact(additional);
    }

    pub fn try_reserve(&mut self, additional: usize) -> Result<(), TryReserveError> {
        self.0.try_reserve(additional)
    }

    pub fn try_reserve_exact(&mut self, additional: usize) -> Result<(), TryReserveError> {
        self.0.try_reserve_exact(additional)
    }

    pub fn shrink_to_fit(&mut self) {
        self.0.shrink_to_fit();
    }

    pub fn shrink_to(&mut self, min_capacity: usize) {
        self.0.shrink_to(min_capacity);
    }

    pub fn push(&mut self, ch: char) {
        let mut buf = [0u8; 4];
        self.push_str(ch.encode_utf8(&mut buf));
    }

    pub fn truncate(&mut self, new_len: usize) {
        if !self.as_str().is_char_boundary(new_len) {
            panic!("truncated string would not end on a character boundary");
        }
        unsafe {
            self.0.set_len(new_len);
        }
    }

    pub fn pop(&mut self) -> Option<char> {
        let len = self.0.len();
        if len == 0 {
            return None;
        }
        unsafe {
            let (ch, ch_len) = read_char_rev(self.0.as_ptr().add(len));
            self.0.set_len(len - ch_len);
            Some(ch)
        }
    }

    pub fn remove(&mut self, idx: usize) -> char {
        if !self.as_str().is_char_boundary(idx) {
            panic!("index is not on a character boundary");
        }
        unsafe {
            let len = self.0.len();
            let ptr = self.0.as_mut_ptr().add(idx);
            let (ch, ch_len) = read_char(ptr);
            core::ptr::copy(ptr.add(ch_len), ptr, len - idx - ch_len);
            self.0.set_len(len - ch_len);
            ch
        }
    }

    pub fn retain<F>(&mut self, mut f: F)
    where
        F: FnMut(char) -> bool,
    {
        struct DropGuard<'a, A: Allocator> {
            bytes: &'a mut Vec<u8, A>,
            src: usize,
            dst: usize,
        }

        impl<'a, A: Allocator> Drop for DropGuard<'a, A> {
            fn drop(&mut self) {
                unsafe {
                    let len = self.bytes.len();
                    let ptr = self.bytes.as_mut_ptr();
                    core::ptr::copy(ptr.add(self.src), ptr.add(self.dst), len - self.src);
                    self.bytes.set_len(len - (self.src - self.dst));
                }
            }
        }

        let mut guard = DropGuard {
            bytes: &mut self.0,
            src: 0,
            dst: 0,
        };

        unsafe {
            let ptr = guard.bytes.as_mut_ptr();
            let len = guard.bytes.len();

            let mut pos = 0usize;
            while guard.dst != len {
                let (ch, ch_len) = read_char(ptr.add(pos));
                if !f(ch) {
                    pos += ch_len;
                    guard.src = pos;
                    guard.dst = pos;
                    break;
                }
                pos += ch_len;
            }

            while guard.dst != len {
                let (ch, ch_len) = read_char(ptr.add(guard.src));
                if f(ch) {
                    core::ptr::copy(ptr.add(guard.src), ptr.add(guard.dst), ch_len);
                    guard.src += ch_len;
                }
                guard.dst += ch_len;
            }
        }
    }

    pub fn insert(&mut self, idx: usize, ch: char) {
        let mut buf = [0u8; 4];
        self.insert_str(idx, ch.encode_utf8(&mut buf));
    }

    pub fn insert_str(&mut self, idx: usize, s: &str) {
        let len = self.len();
        if !self.as_str().is_char_boundary(idx) {
            panic!("index is not on character boundary");
        }
        let bytes = s.as_bytes();
        let ch_len = bytes.len();
        if len + ch_len > self.0.capacity() {
            self.0.reserve(Ord::max(ch_len, len));
        }

        unsafe {
            let ptr = self.0.as_mut_ptr();
            core::ptr::copy(ptr.add(idx), ptr.add(idx + ch_len), len - idx);
            core::ptr::copy(bytes.as_ptr(), ptr.add(idx), ch_len);
            self.0.set_len(len + ch_len);
        }
    }

    pub const unsafe fn as_mut_vec(&mut self) -> &mut Vec<u8, A> {
        &mut self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn clear(&mut self) {
        unsafe {
            self.0.set_len(0);
        }
    }

    pub fn drain<R>(&mut self, range: R) -> Drain<'_, A>
    where
        R: core::ops::RangeBounds<usize>,
    {
        let core::ops::Range { start, end } = crate::range(range, self.len());
        Drain {
            bytes: &mut self.0,
            orig_start: start,
            orig_end: end,
            start,
            end,
        }
    }

    pub fn into_chars(self) -> IntoChars<A> {
        let len = self.0.len();
        IntoChars {
            bytes: self.0,
            start: 0,
            end: len,
        }
    }

    pub fn replace_range<R>(&mut self, range: R, replace_with: &str)
    where
        R: core::ops::RangeBounds<usize>,
    {
        let old_len = self.0.len();
        let core::ops::Range { start, end } = crate::range(range, old_len);
        if !self.as_str().is_char_boundary(start) {
            panic!("range does not start on a character boundary");
        }
        if !self.as_str().is_char_boundary(end) {
            panic!("range does not end on a character boundary");
        }

        let bytes = replace_with.as_bytes();
        let replace_len = bytes.len();
        let remove_len = end - start;
        let new_len = old_len - remove_len + replace_len;
        unsafe {
            if new_len > self.0.capacity() {
                let (old_ptr, _, old_cap, alloc) =
                    core::ptr::read(&self.0).into_raw_parts_with_alloc();
                let mut new_bytes = Vec::with_capacity_in(new_len, alloc);
                let ptr = new_bytes.as_mut_ptr();
                core::ptr::copy_nonoverlapping(old_ptr, ptr, start);
                core::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.add(start), replace_len);
                core::ptr::copy_nonoverlapping(
                    old_ptr.add(start + remove_len),
                    ptr.add(start + replace_len),
                    old_len - (start + remove_len),
                );
                new_bytes.allocator().deallocate(
                    NonNull::new_unchecked(old_ptr),
                    Layout::array::<u8>(old_cap).unwrap_unchecked(),
                );
                core::ptr::write(&mut self.0, new_bytes);
            } else {
                let ptr = self.0.as_mut_ptr();
                if remove_len != replace_len {
                    core::ptr::copy(
                        ptr.add(start + remove_len),
                        ptr.add(start + replace_len),
                        old_len - (start + remove_len),
                    );
                }
                core::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.add(start), replace_len);
                self.0.set_len(new_len);
            }
        }
    }

    pub fn into_boxed_str(self) -> Box<str, A> {
        let Self(mut bytes) = self;
        bytes.shrink_to_fit();
        unsafe {
            let (ptr, len, _, alloc) = bytes.into_raw_parts_with_alloc();
            let ptr = core::ptr::slice_from_raw_parts_mut(ptr, len);
            Box::from_raw_in(ptr as *mut str, alloc)
        }
    }

    pub fn leak<'a>(self) -> &'a mut str
    where
        A: 'a,
    {
        unsafe { str::from_utf8_unchecked_mut(self.0.leak()) }
    }
}

impl<A: Allocator + Clone> String<A> {
    pub fn split_off(&mut self, at: usize) -> Self {
        if !self.as_str().is_char_boundary(at) {
            panic!("index is not on a character boundary");
        }

        Self(self.0.split_off(at))
    }
}

unsafe fn read_char(ptr: *const u8) -> (char, usize) {
    unsafe {
        let b0 = *ptr;
        let (ch, len) = if b0 < 0x80 {
            (b0 as u32, 1)
        } else if b0 < 0xe0 {
            let b1 = *ptr.add(1);
            let ch = (((b0 as u32) & 0x1f) << 6) | ((b1 as u32) & 0x3f);
            (ch, 2)
        } else if b0 < 0xf0 {
            let b1 = *ptr.add(1);
            let b2 = *ptr.add(2);
            let ch =
                (((b0 as u32) & 0x0f) << 12) | (((b1 as u32) & 0x3f) << 6) | ((b2 as u32) & 0x3f);
            (ch, 3)
        } else {
            let b1 = *ptr.add(1);
            let b2 = *ptr.add(2);
            let b3 = *ptr.add(3);
            let ch = (((b0 as u32) & 7) << 18)
                | (((b1 as u32) & 0x3f) << 12)
                | (((b2 as u32) & 0x3f) << 6)
                | ((b3 as u32) & 0x3f);
            (ch, 4)
        };
        (char::from_u32_unchecked(ch), len)
    }
}

unsafe fn read_char_rev(ptr: *const u8) -> (char, usize) {
    unsafe {
        let ptr = ptr.sub(1);
        let mut len = 0usize;
        let mut ch = 0u32;
        loop {
            crate::assume(len < 4);
            let b = *ptr.sub(len);
            if (b & 0xc0) == 0x80 {
                ch |= ((b & 0x3f) as u32) << (len * 6);
            } else {
                match len {
                    0 => ch = b as u32,
                    1 => ch |= ((b & 0x1f) as u32) << 6,
                    2 => ch |= ((b & 0x0f) as u32) << 12,
                    3 => ch |= ((b & 7) as u32) << 18,
                    _ => core::hint::unreachable_unchecked(),
                }
                break;
            }
            len += 1;
        }

        (char::from_u32_unchecked(ch), len + 1)
    }
}

impl<A: Allocator> FromUtf8Error<A> {
    pub fn as_bytes(&self) -> &[u8] {
        self.bytes.as_slice()
    }

    pub fn into_utf8_lossy(self) -> String<A> {
        let Self { error, bytes } = self;
        let (ptr, len, cap, alloc) = bytes.into_raw_parts_with_alloc();
        let mut buf = Vec::with_capacity_in(len.wrapping_add(2), alloc);

        struct DropGuard<'a, A: Allocator> {
            ptr: *mut u8,
            cap: usize,
            buf: &'a mut Vec<u8, A>,
        }

        impl<'a, A: Allocator> Drop for DropGuard<'a, A> {
            fn drop(&mut self) {
                unsafe {
                    self.buf.allocator().deallocate(
                        NonNull::new_unchecked(self.ptr),
                        Layout::array::<u8>(self.cap).unwrap_unchecked(),
                    );
                }
            }
        }

        unsafe {
            let guard = DropGuard {
                ptr,
                cap,
                buf: &mut buf,
            };

            guard
                .buf
                .extend_from_slice(core::slice::from_raw_parts(ptr, error.valid_up_to()));
            guard.buf.extend_from_slice(&[0xef, 0xbf, 0xbd]);
            let mut pos = if let Some(err_len) = error.error_len() {
                error.valid_up_to() + err_len
            } else {
                len
            };
            while let Err(err) =
                str::from_utf8(core::slice::from_raw_parts(ptr.add(pos), len - pos))
            {
                guard.buf.extend_from_slice(core::slice::from_raw_parts(
                    ptr.add(pos),
                    err.valid_up_to(),
                ));
                guard.buf.extend_from_slice(&[0xef, 0xbf, 0xbd]);
                let Some(err_len) = err.error_len() else {
                    pos = len;
                    break;
                };
                pos += err.valid_up_to() + err_len;
            }
            guard
                .buf
                .extend_from_slice(core::slice::from_raw_parts(ptr.add(pos), len - pos));
        }
        String(buf)
    }

    pub fn into_bytes(self) -> Vec<u8, A> {
        self.bytes
    }

    pub fn utf8_error(&self) -> Utf8Error {
        self.error
    }
}

impl<A: Allocator + Clone> Clone for FromUtf8Error<A> {
    fn clone(&self) -> Self {
        Self {
            error: self.error.clone(),
            bytes: self.bytes.clone(),
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.error.clone_from(&source.error);
        self.bytes.clone_from(&source.bytes);
    }
}

impl<A: Allocator> core::fmt::Debug for FromUtf8Error<A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.debug_struct("FromUtf8Error")
            .field("bytes", &self.bytes)
            .field("error", &self.error)
            .finish()
    }
}

impl<A: Allocator> core::fmt::Display for FromUtf8Error<A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        core::fmt::Display::fmt(&self.error, f)
    }
}

impl<A: Allocator> core::error::Error for FromUtf8Error<A> {}

impl<A1: Allocator, A2: Allocator> PartialEq<FromUtf8Error<A2>> for FromUtf8Error<A1> {
    fn eq(&self, other: &FromUtf8Error<A2>) -> bool {
        PartialEq::eq(&self.error, &other.error) && PartialEq::eq(&self.bytes, &other.bytes)
    }
}

impl core::fmt::Display for FromUtf16Error {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        core::fmt::Display::fmt("invalid utf-16: lone surrogate found", f)
    }
}

impl core::error::Error for FromUtf16Error {}

impl<'a, A: Allocator> Drain<'a, A> {
    pub fn as_bytes(&self) -> &[u8] {
        unsafe {
            core::slice::from_raw_parts(self.bytes.as_ptr().add(self.start), self.end - self.start)
        }
    }

    pub fn as_str(&self) -> &str {
        unsafe { str::from_utf8_unchecked(self.as_bytes()) }
    }
}

impl<'a, A: Allocator> AsRef<[u8]> for Drain<'a, A> {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl<'a, A: Allocator> AsRef<str> for Drain<'a, A> {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl<'a, A: Allocator> Iterator for Drain<'a, A> {
    type Item = char;

    fn next(&mut self) -> Option<char> {
        if self.start == self.end {
            return None;
        }
        unsafe {
            let (ch, ch_len) = read_char(self.bytes.as_ptr().add(self.start));
            self.start += ch_len;
            Some(ch)
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.bytes.len();
        let min_chars = (len / 4) + ((len % 4 != 0) as usize);
        (min_chars, Some(len))
    }

    fn last(mut self) -> Option<char> {
        self.next_back()
    }
}

impl<'a, A: Allocator> DoubleEndedIterator for Drain<'a, A> {
    fn next_back(&mut self) -> Option<char> {
        if self.start == self.end {
            return None;
        }
        unsafe {
            let (ch, ch_len) = read_char_rev(self.bytes.as_ptr().add(self.end));
            self.end -= ch_len;
            Some(ch)
        }
    }
}

impl<'a, A: Allocator> core::iter::FusedIterator for Drain<'a, A> {}

impl<'a, A: Allocator> Drop for Drain<'a, A> {
    fn drop(&mut self) {
        unsafe {
            let len = self.bytes.len();
            let ptr = self.bytes.as_mut_ptr();
            let start = self.orig_start;
            let end = self.orig_end;
            core::ptr::copy(ptr.add(end), ptr.add(start), len - end);
            self.bytes.set_len(len - (end - start));
        }
    }
}

unsafe impl<'a, A: Allocator + Send> Send for Drain<'a, A> {}

unsafe impl<'a, A: Allocator + Sync> Sync for Drain<'a, A> {}

impl<A: Allocator> IntoChars<A> {
    pub fn as_bytes(&self) -> &[u8] {
        unsafe { core::slice::from_raw_parts(self.bytes.as_ptr(), self.bytes.len()) }
    }

    pub fn as_str(&self) -> &str {
        unsafe { str::from_utf8_unchecked(self.as_bytes()) }
    }

    pub fn into_string(self) -> String<A> {
        let Self {
            mut bytes,
            start,
            end,
        } = self;
        unsafe {
            let ptr = bytes.as_mut_ptr();
            let len = end - start;
            if start != 0 {
                core::ptr::copy(ptr.add(start), ptr, len);
            }
            bytes.set_len(len);
        }
        String(bytes)
    }
}

impl<A: Allocator + Clone> Clone for IntoChars<A> {
    fn clone(&self) -> Self {
        let len = self.end - self.start;
        let mut bytes = Vec::with_capacity_in(len, self.bytes.allocator().clone());
        unsafe {
            core::ptr::copy_nonoverlapping(
                self.bytes.as_ptr().add(self.start),
                bytes.as_mut_ptr(),
                len,
            );
            bytes.set_len(len);
        }
        Self {
            bytes,
            start: 0,
            end: len,
        }
    }

    fn clone_from(&mut self, other: &Self) {
        let len = other.end - other.start;
        if self.bytes.capacity() < len {
            unsafe {
                self.bytes.set_len(0);
            }
            self.bytes.shrink_to_fit();
            self.bytes.reserve(len);
        }
        unsafe {
            core::ptr::copy_nonoverlapping(
                other.bytes.as_ptr().add(other.start),
                self.bytes.as_mut_ptr(),
                len,
            );
            self.bytes.set_len(len);
        }
    }
}

impl<A: Allocator> core::fmt::Debug for IntoChars<A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.debug_tuple("IntoChars").field(&self.as_str()).finish()
    }
}

impl<A: Allocator> Iterator for IntoChars<A> {
    type Item = char;

    fn next(&mut self) -> Option<char> {
        if self.start == self.end {
            return None;
        }
        unsafe {
            let (ch, ch_len) = read_char(self.bytes.as_ptr().add(self.start));
            self.start += ch_len;
            Some(ch)
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.bytes.len();
        let min_chars = (len / 4) + ((len % 4 != 0) as usize);
        (min_chars, Some(len))
    }

    fn last(mut self) -> Option<char> {
        self.next_back()
    }
}

impl<A: Allocator> DoubleEndedIterator for IntoChars<A> {
    fn next_back(&mut self) -> Option<char> {
        if self.start == self.end {
            return None;
        }
        unsafe {
            let (ch, ch_len) = read_char_rev(self.bytes.as_ptr().add(self.end));
            self.end -= ch_len;
            Some(ch)
        }
    }
}

impl<A: Allocator> core::iter::FusedIterator for IntoChars<A> {}

impl<A: Allocator> core::borrow::Borrow<str> for String<A> {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl<A: Allocator> core::borrow::BorrowMut<str> for String<A> {
    fn borrow_mut(&mut self) -> &mut str {
        self.as_mut_str()
    }
}

impl<A: Allocator> AsRef<str> for String<A> {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl<A: Allocator> AsMut<str> for String<A> {
    fn as_mut(&mut self) -> &mut str {
        self.as_mut_str()
    }
}

impl<A: Allocator> AsRef<[u8]> for String<A> {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

#[cfg(feature = "std")]
impl<A: Allocator> AsRef<std::ffi::OsStr> for String<A> {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.as_str().as_ref()
    }
}

#[cfg(feature = "std")]
impl<A: Allocator> AsRef<std::path::Path> for String<A> {
    fn as_ref(&self) -> &std::path::Path {
        self.as_str().as_ref()
    }
}

impl<A: Allocator> core::ops::Deref for String<A> {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl<A: Allocator> core::ops::DerefMut for String<A> {
    fn deref_mut(&mut self) -> &mut str {
        self.as_mut_str()
    }
}

impl<A: Allocator + Clone> Clone for String<A> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }

    fn clone_from(&mut self, other: &Self) {
        self.0.clone_from(&other.0);
    }
}

impl<A: Allocator> core::fmt::Debug for String<A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        core::fmt::Debug::fmt(self.as_str(), f)
    }
}

impl<A: Allocator> core::fmt::Display for String<A> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        core::fmt::Display::fmt(self.as_str(), f)
    }
}

impl<A: Allocator + Default> Default for String<A> {
    fn default() -> Self {
        Self(Vec::default())
    }
}

impl<A: Allocator> core::ops::Add<&str> for String<A> {
    type Output = Self;

    fn add(mut self, other: &str) -> Self {
        self.push_str(other);
        self
    }
}

impl<A: Allocator> core::ops::AddAssign<&str> for String<A> {
    fn add_assign(&mut self, other: &str) {
        self.push_str(other);
    }
}

impl<A: Allocator> Extend<char> for String<A> {
    fn extend<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = char>,
    {
        let iter = iter.into_iter();
        self.reserve(iter.size_hint().0);
        iter.for_each(move |ch| self.push(ch));
    }
}

impl<'a, A: Allocator> Extend<&'a char> for String<A> {
    fn extend<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = &'a char>,
    {
        self.extend(iter.into_iter().copied())
    }
}

impl<'a, A: Allocator> Extend<&'a str> for String<A> {
    fn extend<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = &'a str>,
    {
        iter.into_iter().for_each(move |s| self.push_str(s));
    }
}

impl<A1: Allocator, A2: Allocator> Extend<Box<str, A2>> for String<A1> {
    fn extend<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = Box<str, A2>>,
    {
        iter.into_iter().for_each(move |s| self.push_str(&s));
    }
}

impl<A1: Allocator, A2: Allocator> Extend<String<A2>> for String<A1> {
    fn extend<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = String<A2>>,
    {
        iter.into_iter().for_each(move |s| self.push_str(&s));
    }
}

impl<A: Allocator> FromIn<&str> for String<A> {
    type Alloc = A;

    fn from_in(s: &str, alloc: A) -> Self {
        Self(Vec::from_in(s.as_bytes(), alloc))
    }
}

impl<A: Allocator + Default> From<&str> for String<A> {
    fn from(s: &str) -> Self {
        Self::from_in(s, A::default())
    }
}

impl<A: Allocator> FromIn<&mut str> for String<A> {
    type Alloc = A;

    fn from_in(s: &mut str, alloc: A) -> Self {
        Self(Vec::from_in(s.as_bytes(), alloc))
    }
}

impl<A: Allocator + Default> From<&mut str> for String<A> {
    fn from(s: &mut str) -> Self {
        Self::from_in(s, A::default())
    }
}

impl<A1: Allocator, A2: Allocator> FromIn<String<A2>> for String<A1> {
    type Alloc = A1;

    fn from_in(s: String<A2>, alloc: A1) -> Self {
        Self::from_in(s.as_str(), alloc)
    }
}

impl<A1: Allocator, A2: Allocator> FromIn<&String<A2>> for String<A1> {
    type Alloc = A1;

    fn from_in(s: &String<A2>, alloc: A1) -> Self {
        Self::from_in(s.as_str(), alloc)
    }
}

impl<A: Allocator + Clone> From<&String<A>> for String<A> {
    fn from(s: &String<A>) -> Self {
        s.clone()
    }
}

impl<A1: Allocator, A2: Allocator> FromIn<Box<str, A2>> for String<A1> {
    type Alloc = A1;

    fn from_in(s: Box<str, A2>, alloc: A1) -> Self {
        Self::from_in(&*s, alloc)
    }
}

impl<A: Allocator> From<Box<str, A>> for String<A> {
    fn from(s: Box<str, A>) -> Self {
        unsafe {
            let len = s.len();
            let (ptr, alloc) = Box::into_raw_with_allocator(s);
            Self(Vec::from_raw_parts_in(ptr as *mut u8, len, len, alloc))
        }
    }
}

impl<A: Allocator> FromIn<char> for String<A> {
    type Alloc = A;

    fn from_in(ch: char, alloc: A) -> Self {
        let mut buf = [0u8; 4];
        Self::from_in(ch.encode_utf8(&mut buf), alloc)
    }
}

impl<A: Allocator + Default> From<char> for String<A> {
    fn from(ch: char) -> Self {
        Self::from_in(ch, A::default())
    }
}

impl<'a, A1: Allocator, A2: Allocator + Send + Sync + 'a> FromIn<String<A2>>
    for Box<dyn core::error::Error + Send + Sync + 'a, A1>
{
    type Alloc = A1;

    fn from_in(err: String<A2>, alloc: A1) -> Self {
        struct StringError<A: Allocator>(String<A>);

        impl<A: Allocator> core::fmt::Debug for StringError<A> {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                core::fmt::Debug::fmt(&self.0, f)
            }
        }

        impl<A: Allocator> core::fmt::Display for StringError<A> {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                core::fmt::Display::fmt(&self.0, f)
            }
        }

        impl<A: Allocator> core::error::Error for StringError<A> {
            #[allow(deprecated)]
            fn description(&self) -> &str {
                &self.0
            }
        }

        let (ptr, alloc) = Box::into_raw_with_allocator(Box::new_in(StringError(err), alloc));
        unsafe { Box::from_raw_in(ptr as *mut _, alloc) }
    }
}

impl<'a, A1: Allocator + Default, A2: Allocator + Send + Sync + 'a> From<String<A2>>
    for Box<dyn core::error::Error + Send + Sync + 'a, A1>
{
    fn from(err: String<A2>) -> Self {
        Self::from_in(err, A1::default())
    }
}

impl<'a, A1: Allocator, A2: Allocator + 'a> FromIn<String<A2>>
    for Box<dyn core::error::Error + 'a, A1>
{
    type Alloc = A1;

    fn from_in(err: String<A2>, alloc: A1) -> Self {
        struct StringError<A: Allocator>(String<A>);

        impl<A: Allocator> core::fmt::Debug for StringError<A> {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                core::fmt::Debug::fmt(&self.0, f)
            }
        }

        impl<A: Allocator> core::fmt::Display for StringError<A> {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                core::fmt::Display::fmt(&self.0, f)
            }
        }

        impl<A: Allocator> core::error::Error for StringError<A> {
            #[allow(deprecated)]
            fn description(&self) -> &str {
                &self.0
            }
        }

        let (ptr, alloc) = Box::into_raw_with_allocator(Box::new_in(StringError(err), alloc));
        unsafe { Box::from_raw_in(ptr as *mut _, alloc) }
    }
}

impl<'a, A1: Allocator + Default, A2: Allocator + 'a> From<String<A2>>
    for Box<dyn core::error::Error + 'a, A1>
{
    fn from(err: String<A2>) -> Self {
        Self::from_in(err, A1::default())
    }
}

impl<A1: Allocator, A2: Allocator> FromIn<String<A2>> for Box<str, A1> {
    type Alloc = A1;

    fn from_in(s: String<A2>, alloc: A1) -> Box<str, A1> {
        String::from_in(&s, alloc).into_boxed_str()
    }
}

impl<A: Allocator> From<String<A>> for Box<str, A> {
    fn from(s: String<A>) -> Self {
        s.into_boxed_str()
    }
}

impl<A1: Allocator, A2: Allocator> FromIn<String<A2>> for Vec<u8, A1> {
    type Alloc = A1;

    fn from_in(s: String<A2>, alloc: A1) -> Self {
        Vec::from_in(s.as_bytes(), alloc)
    }
}

impl<A: Allocator> From<String<A>> for Vec<u8, A> {
    fn from(s: String<A>) -> Self {
        s.into_bytes()
    }
}

impl<A: Allocator> FromIteratorIn<char> for String<A> {
    type Alloc = A;

    fn from_iter_in<I>(iter: I, alloc: A) -> Self
    where
        I: IntoIterator<Item = char>,
    {
        let mut s = Self::new_in(alloc);
        s.extend(iter);
        s
    }
}

impl<A: Allocator + Default> FromIterator<char> for String<A> {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = char>,
    {
        Self::from_iter_in(iter, A::default())
    }
}

impl<'a, A: Allocator> FromIteratorIn<&'a char> for String<A> {
    type Alloc = A;

    fn from_iter_in<I>(iter: I, alloc: A) -> Self
    where
        I: IntoIterator<Item = &'a char>,
    {
        let mut s = Self::new_in(alloc);
        s.extend(iter);
        s
    }
}

impl<'a, A: Allocator + Default> FromIterator<&'a char> for String<A> {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = &'a char>,
    {
        Self::from_iter_in(iter, A::default())
    }
}

impl<'a, A: Allocator> FromIteratorIn<&'a str> for String<A> {
    type Alloc = A;

    fn from_iter_in<I>(iter: I, alloc: A) -> Self
    where
        I: IntoIterator<Item = &'a str>,
    {
        let mut s = Self::new_in(alloc);
        s.extend(iter);
        s
    }
}

impl<'a, A: Allocator + Default> FromIterator<&'a str> for String<A> {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = &'a str>,
    {
        Self::from_iter_in(iter, A::default())
    }
}

impl<A1: Allocator, A2: Allocator> FromIteratorIn<Box<str, A2>> for String<A1> {
    type Alloc = A1;

    fn from_iter_in<I>(iter: I, alloc: A1) -> Self
    where
        I: IntoIterator<Item = Box<str, A2>>,
    {
        let mut s = Self::new_in(alloc);
        s.extend(iter);
        s
    }
}

impl<A1: Allocator + Default, A2: Allocator> FromIterator<Box<str, A2>> for String<A1> {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = Box<str, A2>>,
    {
        Self::from_iter_in(iter, A1::default())
    }
}

impl<A1: Allocator, A2: Allocator> FromIteratorIn<String<A2>> for String<A1> {
    type Alloc = A1;

    fn from_iter_in<I>(iter: I, alloc: A1) -> Self
    where
        I: IntoIterator<Item = String<A2>>,
    {
        let mut s = Self::new_in(alloc);
        s.extend(iter);
        s
    }
}

impl<A1: Allocator + Default, A2: Allocator> FromIterator<String<A2>> for String<A1> {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = String<A2>>,
    {
        Self::from_iter_in(iter, A1::default())
    }
}

impl<A1: Allocator, A2: Allocator> FromIteratorIn<String<A2>> for Box<str, A1> {
    type Alloc = A1;

    fn from_iter_in<I>(iter: I, alloc: A1) -> Self
    where
        I: IntoIterator<Item = String<A2>>,
    {
        String::from_iter_in(iter, alloc).into_boxed_str()
    }
}

impl<A1: Allocator + Default, A2: Allocator> FromIterator<String<A2>> for Box<str, A1> {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = String<A2>>,
    {
        Self::from_iter_in(iter, A1::default())
    }
}

impl<A: Allocator> FromStrIn for String<A> {
    type Alloc = A;
    type Err = core::convert::Infallible;

    fn from_str_in(s: &str, alloc: A) -> Result<Self, Self::Err> {
        Ok(Self::from_in(s, alloc))
    }
}

impl<A: Allocator + Default> core::str::FromStr for String<A> {
    type Err = core::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_str_in(s, A::default())
    }
}

impl<A: Allocator> core::hash::Hash for String<A> {
    fn hash<H>(&self, state: &mut H)
    where
        H: core::hash::Hasher,
    {
        self.as_str().hash(state);
    }
}

impl<I, A> core::ops::Index<I> for String<A>
where
    I: core::slice::SliceIndex<str>,
    A: Allocator,
{
    type Output = I::Output;

    fn index(&self, index: I) -> &I::Output {
        self.as_str().index(index)
    }
}

impl<I, A> core::ops::IndexMut<I> for String<A>
where
    I: core::slice::SliceIndex<str>,
    A: Allocator,
{
    fn index_mut(&mut self, index: I) -> &mut I::Output {
        self.as_mut_str().index_mut(index)
    }
}

#[cfg(feature = "std")]
impl<A: Allocator> std::net::ToSocketAddrs for String<A> {
    type Iter = std::vec::IntoIter<std::net::SocketAddr>;

    fn to_socket_addrs(&self) -> std::io::Result<Self::Iter> {
        self.as_str().to_socket_addrs()
    }
}

impl<A1: Allocator, A2: Allocator> TryFromIn<Vec<u8, A2>> for String<A1> {
    type Alloc = A1;
    type Error = FromUtf8Error<A2>;

    fn try_from_in(bytes: Vec<u8, A2>, alloc: A1) -> Result<Self, Self::Error> {
        if let Err(error) = str::from_utf8(bytes.as_slice()) {
            Err(FromUtf8Error { error, bytes })
        } else {
            Ok(Self(Vec::from_in(bytes.as_slice(), alloc)))
        }
    }
}

impl<A: Allocator> TryFrom<Vec<u8, A>> for String<A> {
    type Error = FromUtf8Error<A>;

    fn try_from(bytes: Vec<u8, A>) -> Result<Self, Self::Error> {
        Self::from_utf8(bytes)
    }
}

impl<A: Allocator> core::fmt::Write for String<A> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.push_str(s);
        Ok(())
    }

    fn write_char(&mut self, ch: char) -> core::fmt::Result {
        self.push(ch);
        Ok(())
    }
}

impl<A1: Allocator, A2: Allocator> PartialEq<String<A2>> for String<A1> {
    fn eq(&self, other: &String<A2>) -> bool {
        PartialEq::eq(self.as_str(), other.as_str())
    }
}

impl<A: Allocator> PartialEq<str> for String<A> {
    fn eq(&self, other: &str) -> bool {
        PartialEq::eq(self.as_str(), other)
    }
}

impl<A: Allocator> PartialEq<String<A>> for str {
    fn eq(&self, other: &String<A>) -> bool {
        PartialEq::eq(self, other.as_str())
    }
}

impl<A: Allocator> PartialEq<&str> for String<A> {
    fn eq(&self, other: &&str) -> bool {
        PartialEq::eq(self.as_str(), *other)
    }
}

impl<A: Allocator> PartialEq<String<A>> for &str {
    fn eq(&self, other: &String<A>) -> bool {
        PartialEq::eq(*self, other.as_str())
    }
}

impl<A: Allocator> Eq for String<A> {}

impl<A1: Allocator, A2: Allocator> PartialOrd<String<A2>> for String<A1> {
    fn partial_cmp(&self, other: &String<A2>) -> Option<core::cmp::Ordering> {
        PartialOrd::partial_cmp(self.as_str(), other.as_str())
    }
}

impl<A: Allocator> Ord for String<A> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        Ord::cmp(self.as_str(), other.as_str())
    }
}

#[cfg(feature = "serde")]
impl<A: Allocator> serde::Serialize for String<A> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.as_str().serialize(serializer)
    }
}

#[cfg(feature = "serde")]
impl<'de, A: Allocator + Default> serde::Deserialize<'de> for String<A> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use core::marker::PhantomData;

        struct Visitor<A>(PhantomData<fn() -> A>);

        impl<'de, A: Allocator + Default> serde::de::Visitor<'de> for Visitor<A> {
            type Value = String<A>;

            fn expecting(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.write_str("a UTF-8 string")
            }

            fn visit_char<E>(self, v: char) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(v.into())
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(v.into())
            }

            fn visit_bytes<E>(self, v: &[u8]) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                match str::from_utf8(v) {
                    Ok(s) => Ok(s.into()),
                    Err(_) => Err(E::invalid_value(serde::de::Unexpected::Bytes(v), &self)),
                }
            }
        }

        deserializer.deserialize_str(Visitor(PhantomData))
    }
}
