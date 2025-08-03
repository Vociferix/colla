use crate::alloc::Allocator;
use core::convert::Infallible;

pub trait TryFromIn<T>: Sized {
    type Alloc: Allocator;
    type Error;

    fn try_from_in(value: T, alloc: Self::Alloc) -> Result<Self, Self::Error>;
}

pub trait FromIn<T>: Sized {
    type Alloc: Allocator;

    fn from_in(value: T, alloc: Self::Alloc) -> Self;
}

pub trait TryIntoIn<T>: Sized {
    type Alloc: Allocator;
    type Error;

    fn try_into_in(self, alloc: Self::Alloc) -> Result<T, Self::Error>;
}

pub trait IntoIn<T>: Sized {
    type Alloc: Allocator;

    fn into_in(self, alloc: Self::Alloc) -> T;
}

impl<T, U> TryFromIn<U> for T
where
    T: FromIn<U>,
{
    type Alloc = <T as FromIn<U>>::Alloc;
    type Error = Infallible;

    fn try_from_in(value: U, alloc: Self::Alloc) -> Result<Self, Infallible> {
        Ok(Self::from_in(value, alloc))
    }
}

impl<T, U> TryIntoIn<U> for T
where
    U: TryFromIn<T>,
{
    type Alloc = U::Alloc;
    type Error = U::Error;

    fn try_into_in(self, alloc: Self::Alloc) -> Result<U, Self::Error> {
        U::try_from_in(self, alloc)
    }
}

impl<T, U> IntoIn<U> for T
where
    U: FromIn<T>,
{
    type Alloc = U::Alloc;

    fn into_in(self, alloc: Self::Alloc) -> U {
        U::from_in(self, alloc)
    }
}
