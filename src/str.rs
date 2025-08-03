use crate::alloc::Allocator;

pub trait FromStrIn: Sized {
    type Alloc: Allocator;
    type Err;

    fn from_str_in(s: &str, alloc: Self::Alloc) -> Result<Self, Self::Err>;
}

mod sealed {
    pub trait Sealed {}

    impl Sealed for str {}
}

pub trait ParseIn: sealed::Sealed {
    fn parse_in<T: FromStrIn>(&self, alloc: T::Alloc) -> Result<T, T::Err>;
}

impl ParseIn for str {
    fn parse_in<T: FromStrIn>(&self, alloc: T::Alloc) -> Result<T, T::Err> {
        T::from_str_in(self, alloc)
    }
}
