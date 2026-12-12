//! **What a verification hands on** (IS-117). Checking a credential and opening a session, or changing a password, are two steps, and
//! the account can change between them: a password is set, the account is disabled. So a verification does not answer "yes" alone; it
//! answers *yes, to this*, and the act that relies on it is made conditional on *this* still being so
//! ([`SessionStore::create_for`](crate::SessionStore::create_for), [`AccountService::change_password`](crate::AccountService::change_password)).
//!
//! **Only this crate makes a proof**: the fields are private and there is no public constructor.

use planeter_store::UserId;

use crate::hashing::PasswordHash;

/// A password was verified: the account, and the stored hash it was verified against (the fresh one, when the sign-in replaced an
/// older one).
#[derive(Clone, PartialEq, Eq)]
pub struct PasswordProof {
    user: UserId,
    hash: PasswordHash,
}

impl PasswordProof {
    pub(crate) fn new(user: UserId, hash: PasswordHash) -> Self {
        Self { user, hash }
    }

    /// The account.
    pub fn user(&self) -> &UserId {
        &self.user
    }

    /// The stored hash the password was verified against: what a store compares the account's hash with.
    pub fn verified_hash(&self) -> &PasswordHash {
        &self.hash
    }
}

/// Without the hash: a proof may be printed, a password's verifier is not.
impl std::fmt::Debug for PasswordProof {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PasswordProof")
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

/// The provider's verified identity is linked to this account, and the account was active when it was looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderProof {
    user: UserId,
}

impl ProviderProof {
    pub(crate) fn new(user: UserId) -> Self {
        Self { user }
    }

    /// The account.
    pub fn user(&self) -> &UserId {
        &self.user
    }
}

/// What a session is opened for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInProof {
    Password(PasswordProof),
    Provider(ProviderProof),
}

impl SignInProof {
    /// The account.
    pub fn user(&self) -> &UserId {
        match self {
            SignInProof::Password(p) => p.user(),
            SignInProof::Provider(p) => p.user(),
        }
    }
}
