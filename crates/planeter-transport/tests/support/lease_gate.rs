//! **A stand-in that holds the lease** (RFC 016 Amendment 1 R-3, handoff 4b F2), the way D2a's tests hold a moment: by a latch the test controls,
//! never by a clock.
//!
//! The gate stands in front of the lease records. When it is armed for an operation (`"sync accept"`, `"archive export"`, `"delivery install"`,
//! `"recovery"`), the next lease granted for that operation **has taken the slot and is held here** — after the request's door, after its upload,
//! and before the service has its lease in hand. The test waits until that moment is reached (so the request is certainly past the door), does
//! what it wants there (revokes a grant, through the real store), and releases the request. (The waiting is the test's own: it polls
//! [`LeaseGate::reached`].)

#![allow(dead_code)]

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use planeter_store::{HolderRecord, LeaseRecordStore, StoreError};

#[derive(Default)]
struct State {
    armed: Option<String>,
    reached: bool,
    released: bool,
}

pub struct LeaseGate {
    inner: Arc<dyn LeaseRecordStore>,
    state: Mutex<State>,
    changed: Condvar,
}

impl LeaseGate {
    pub fn new(inner: Arc<dyn LeaseRecordStore>) -> Arc<Self> {
        Arc::new(LeaseGate {
            inner,
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
        })
    }

    /// The next grant for `operation` is held after it takes the slot, until [`LeaseGate::release`].
    pub fn arm(&self, operation: &str) {
        *self.state.lock().unwrap() = State {
            armed: Some(operation.to_owned()),
            reached: false,
            released: false,
        };
    }

    /// Whether a grant is being held.
    pub fn reached(&self) -> bool {
        self.state.lock().unwrap().reached
    }

    /// Let the held grant go on (and any later one pass).
    pub fn release(&self) {
        let mut st = self.state.lock().unwrap();
        st.released = true;
        st.armed = None;
        self.changed.notify_all();
    }
}

impl LeaseRecordStore for LeaseGate {
    fn record(&self, holder: &HolderRecord) -> Result<(), StoreError> {
        {
            let mut st = self.state.lock().unwrap();
            if st.armed.as_deref() == Some(holder.operation.as_str()) && !st.reached {
                st.reached = true;
                self.changed.notify_all();
                let end = Instant::now() + Duration::from_secs(120);
                while !st.released {
                    let left = end.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break;
                    }
                    st = self.changed.wait_timeout(st, left).unwrap().0;
                }
            }
        }
        self.inner.record(holder)
    }

    fn clear(&self, holder_id: &str) -> Result<(), StoreError> {
        self.inner.clear(holder_id)
    }

    fn list(&self) -> Result<Vec<HolderRecord>, StoreError> {
        self.inner.list()
    }
}
