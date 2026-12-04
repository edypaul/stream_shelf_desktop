//! Per-host politeness (FR-016, research.md R6): at most 2 concurrent requests to one host,
//! and request starts at least 0.5 s apart. Shared by scans, Check again and catalog
//! downloads.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;

pub const DEFAULT_PER_HOST: usize = 2;
pub const DEFAULT_SPACING: Duration = Duration::from_millis(500);

struct Gate {
    permits: Arc<Semaphore>,
    next_allowed: Mutex<Option<Instant>>,
}

/// Held while a request to the host is in flight.
#[derive(Debug)]
pub struct HostPermit {
    _permit: OwnedSemaphorePermit,
}

pub struct HostGates {
    per_host: usize,
    spacing: Duration,
    gates: Mutex<HashMap<String, Arc<Gate>>>,
}

impl Default for HostGates {
    fn default() -> Self {
        Self::new(DEFAULT_PER_HOST, DEFAULT_SPACING)
    }
}

impl HostGates {
    pub fn new(per_host: usize, spacing: Duration) -> Self {
        Self {
            per_host: per_host.max(1),
            spacing,
            gates: Mutex::new(HashMap::new()),
        }
    }

    fn gate(&self, host: &str) -> Arc<Gate> {
        let mut gates = self.gates.lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(gates.entry(host.to_ascii_lowercase()).or_insert_with(|| {
            Arc::new(Gate {
                permits: Arc::new(Semaphore::new(self.per_host)),
                next_allowed: Mutex::new(None),
            })
        }))
    }

    /// Wait for a slot on `host`, then for its spacing. Cancel-safe: dropping the future
    /// gives the slot back.
    pub async fn acquire(&self, host: &str) -> HostPermit {
        let gate = self.gate(host);
        let permit = Arc::clone(&gate.permits)
            .acquire_owned()
            .await
            .expect("host gate semaphores are never closed");
        let start = {
            let mut next = gate.next_allowed.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            let start = next.map_or(now, |n| n.max(now));
            *next = Some(start + self.spacing);
            start
        };
        tokio::time::sleep_until(start).await;
        HostPermit { _permit: permit }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn third_concurrent_acquire_on_one_host_waits() {
        let gates = Arc::new(HostGates::default());
        let a = gates.acquire("a.test").await;
        let b = gates.acquire("a.test").await;
        let g = Arc::clone(&gates);
        let mut third = tokio::spawn(async move { g.acquire("a.test").await });
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(!third.is_finished(), "two permits are in use");
        drop(a);
        let _c = (&mut third).await.unwrap();
        drop(b);
    }

    #[tokio::test(start_paused = true)]
    async fn acquires_on_one_host_are_half_a_second_apart() {
        let gates = HostGates::default();
        let t0 = Instant::now();
        let p1 = gates.acquire("A.test").await;
        let t1 = Instant::now();
        drop(p1);
        let _p2 = gates.acquire("a.test").await;
        let t2 = Instant::now();
        assert_eq!(t1 - t0, Duration::ZERO);
        assert!(t2 - t1 >= Duration::from_millis(500), "{:?}", t2 - t1);
    }

    #[tokio::test(start_paused = true)]
    async fn different_hosts_do_not_block_each_other() {
        let gates = HostGates::default();
        let t0 = Instant::now();
        let _a1 = gates.acquire("a.test").await;
        let _a2 = gates.acquire("a.test").await;
        let _b1 = gates.acquire("b.test").await;
        let _b2 = gates.acquire("b.test").await;
        // Only the second request to each host waits for spacing; the hosts overlap.
        assert!(Instant::now() - t0 <= Duration::from_millis(1000));
        let _c = gates.acquire("c.test").await;
    }
}
