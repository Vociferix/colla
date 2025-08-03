use crate::alloc::Allocator;

pub trait FromIteratorIn<T>: Sized {
    type Alloc: Allocator;

    fn from_iter_in<I>(iter: I, alloc: Self::Alloc) -> Self
    where
        I: IntoIterator<Item = T>;
}

pub trait CollectIn: Iterator + Sized {
    fn collect_in<T>(self, alloc: T::Alloc) -> T
    where
        T: FromIteratorIn<Self::Item>,
    {
        T::from_iter_in(self, alloc)
    }
}

impl<I: Iterator> CollectIn for I {}
