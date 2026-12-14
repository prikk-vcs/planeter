//! **The re-check under the lease** (RFC 016 Amendment 1 R-3: no act begins after a revocation is committed).
//!
//! A person's request is authorized at the door, **before** its body is read and before the lease is waited for; the upload and the waits are a
//! window in which the grant can be revoked. So the four services that take a repository's lease for a person's act (propose's accept, the export,
//! a delivery's confirmation, the administrator's recovery) are handed **a re-check by the web layer** and call it **once, right after the lease
//! is held and before anything is journalled, derived, sent or run**. The re-check is the web layer's own function, called with the principal it
//! already holds; this crate holds no principal, credential or grant and names no web type.
//!
//! A denial is **the caller's own value**: [`Denied`] carries it through the service's error (the variant `Rechecked` of [`crate::ProposeError`],
//! [`crate::FetchError`], [`crate::DeliveryError`] and [`crate::RecoveryError`]) and the web layer answers it **exactly as the door answers it**. It
//! carries no sentence: nothing here says anything to a person.
//!
//! What has no person passes no re-check, and that is a type, not a flag: the unattended recovery ([`crate::RecoveryService::auto`], the
//! start-up recovery) is a different method with no such parameter, and so are a delivery's completion and the start-up's.

use std::any::Any;
use std::fmt;
use std::sync::Arc;

/// The re-check a person's act is handed: `Ok(())` to go on, or the caller's own refusal. **Called every time, once per act, right after the
/// lease** (not only when the wait was long: the window includes the upload).
pub type Recheck<'a> = &'a (dyn Fn() -> Result<(), Denied> + 'a);

/// The caller's own refusal, carried through a service's error. The transport never looks inside it.
#[derive(Clone)]
pub struct Denied(Arc<dyn Any + Send + Sync>);

impl Denied {
    /// Wrap the caller's value.
    pub fn new<T: Any + Send + Sync>(value: T) -> Self {
        Denied(Arc::new(value))
    }

    /// The caller's value, if it is a `T`.
    #[must_use]
    pub fn value<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref::<T>()
    }
}

impl fmt::Debug for Denied {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Denied(..)")
    }
}

/// Two refusals are equal when they are the same one (the errors that carry it are compared in tests).
impl PartialEq for Denied {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Denied {}
