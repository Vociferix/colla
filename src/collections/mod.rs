#[cfg(all(feature = "alloc", not(feature = "nightly")))]
pub use allocator_api2::collections::{TryReserveError, TryReserveErrorKind};

#[cfg(all(feature = "alloc", feature = "nightly"))]
pub use std_alloc::collections::{TryReserveError, TryReserveErrorKind};

#[cfg(not(feature = "alloc"))]
pub use crate::try_reserve_error::{TryReserveError, TryReserveErrorKind};
