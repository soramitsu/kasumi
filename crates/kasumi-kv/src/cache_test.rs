// Shared fixture-only aggregate credit. Providers keep their existing denial
// hooks and byte ledgers; resizing never allocates another reservation token.
pub(crate) use super::cache_types::{AdmissionError, CacheMemoryLease, CacheMemoryQuote};
use super::cache_types::{CacheMemoryReservation, OwnerFailed, ResidentLease, StorageAdmission};
use std::sync::Arc;

/// The byte ledger behind a fixture's cache memory. It admits everything and
/// records nothing unless the fixture overrides it.
pub(crate) trait Provider: StorageAdmission + 'static {
    fn acquire_cache(&self, _bytes: u64, _first: bool) -> Result<(), AdmissionError> {
        Ok(())
    }
    fn release_cache(&self, _bytes: u64, _last: bool) {}
}

/// The two cache methods of `StorageAdmission` for a fixture that implements
/// [`Provider`]. The argument is this module's path at the call site.
macro_rules! cache_memory_methods {
    ($($cache:ident)::+) => {
        fn quote_cache_memory(
            &self,
            bytes: u64,
        ) -> ::std::result::Result<$($cache)::+::CacheMemoryQuote, $($cache)::+::AdmissionError> {
            $($cache)::+::quote::<Self>(bytes)
        }
        fn reserve_cache_memory(
            self: ::std::sync::Arc<Self>,
            bytes: u64,
        ) -> ::std::result::Result<$($cache)::+::CacheMemoryLease, $($cache)::+::AdmissionError> {
            $($cache)::+::reserve(self, bytes)
        }
    };
}
pub(crate) use cache_memory_methods;

/// No capacity limits or owner failures. Cache leases still use the normal fixture accounting.
#[allow(dead_code, reason = "only some test targets use this provider")]
#[derive(Default)]
pub(crate) struct UnlimitedAdmission;

impl StorageAdmission for UnlimitedAdmission {
    fn check_owner(&self) -> Result<(), OwnerFailed> {
        Ok(())
    }

    fn reserve_workspace(&self, _: u64) -> Result<Box<dyn ResidentLease>, AdmissionError> {
        Ok(Box::new(()))
    }

    fn reserve_growth(&self, _: u64, _: u64) -> Result<(), AdmissionError> {
        Ok(())
    }

    fn settle_growth(&self, _: u64) -> Result<(), OwnerFailed> {
        Ok(())
    }

    fn owner_failed(&self) {}

    self::cache_memory_methods!(self);
}

impl Provider for UnlimitedAdmission {}

struct Token<P: Provider> {
    owner: Arc<P>,
    charged: u64,
}

pub(crate) fn quote<P: Provider>(credit: u64) -> Result<CacheMemoryQuote, AdmissionError> {
    // The erased token box is the sole provider allocation. Include an
    // allocator allowance as the native/provider integration fixtures do.
    CacheMemoryQuote::new(credit, std::mem::size_of::<Token<P>>() as u64 + 64)
        .ok_or(AdmissionError::CapacityDenied)
}

pub(crate) fn reserve<P: Provider>(
    owner: Arc<P>,
    credit: u64,
) -> Result<CacheMemoryLease, AdmissionError> {
    owner
        .check_owner()
        .map_err(|_| AdmissionError::OwnerFailed)?;
    let quote = quote::<P>(credit)?;
    owner.acquire_cache(quote.charged_bytes(), true)?;
    Ok(CacheMemoryLease::new(
        quote,
        Token {
            owner,
            charged: quote.charged_bytes(),
        },
    ))
}

impl<P: Provider> CacheMemoryReservation for Token<P> {
    fn try_grow(&mut self, bytes: u64) -> Result<(), AdmissionError> {
        self.owner
            .check_owner()
            .map_err(|_| AdmissionError::OwnerFailed)?;
        let next = self
            .charged
            .checked_add(bytes)
            .ok_or(AdmissionError::CapacityDenied)?;
        self.owner.acquire_cache(bytes, false)?;
        self.charged = next;
        Ok(())
    }

    fn retain_charge(&mut self, bytes: u64) {
        let released = self
            .charged
            .checked_sub(bytes)
            .expect("cache charge only shrinks");
        self.charged = bytes;
        self.owner.release_cache(released, false);
    }
}

impl<P: Provider> Drop for Token<P> {
    fn drop(&mut self) {
        self.owner.release_cache(self.charged, true);
    }
}
