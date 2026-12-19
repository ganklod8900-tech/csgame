//! A source has to return a short-lived unpredictable challenge from its UDP
//! endpoint before it can reserve a slot or receive a roster. This proves
//! reachability only. No identity or confidentiality is assumed.
use std::{
    collections::VecDeque,
    net::SocketAddr,
    time::{Duration, Instant},
};
use tide_net::Bucket;
const MAX_PENDING: usize = 512;
const TTL: Duration = Duration::from_secs(4);
struct Pending {
    endpoint: SocketAddr,
    nonce: u64,
    challenge: u64,
    created: Instant,
}
pub struct Gate {
    pending: VecDeque<Pending>,
    limit: Bucket,
}
impl Default for Gate {
    fn default() -> Self {
        Self {
            pending: VecDeque::with_capacity(MAX_PENDING),
            limit: Bucket::new(150., 96.),
        }
    }
}
impl Gate {
    pub fn allow(&mut self, now: Instant) -> bool {
        self.limit.allow(now)
    }
    pub fn verify(
        &mut self,
        endpoint: SocketAddr,
        nonce: u64,
        proof: u64,
        now: Instant,
    ) -> Result<(), u64> {
        while self
            .pending
            .front()
            .is_some_and(|p| now.saturating_duration_since(p.created) >= TTL)
        {
            self.pending.pop_front();
        }
        if let Some(p) = self
            .pending
            .iter()
            .find(|p| p.endpoint == endpoint && p.nonce == nonce)
        {
            return if proof == p.challenge {
                Ok(())
            } else {
                Err(p.challenge)
            };
        }
        if self.pending.len() == MAX_PENDING {
            self.pending.pop_front();
        }
        let challenge = rand::random::<u64>().max(1);
        self.pending.push_back(Pending {
            endpoint,
            nonce,
            challenge,
            created: now,
        });
        Err(challenge)
    }
}
pub struct Budget {
    pub packets: Bucket,
    pub handshakes: Bucket,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            // Ten 128 Hz clients plus 20 ms voice blocks may share a NAT.
            packets: Bucket::new(2048., 192.),
            handshakes: Bucket::new(20., 36.),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn challenge_is_scoped_to_nonce_port_and_expiration() {
        let mut gate = Gate::default();
        let now = Instant::now();
        let one = SocketAddr::from(([127, 0, 0, 1], 1010));
        let two = SocketAddr::from(([127, 0, 0, 1], 1011));
        let proof = gate.verify(one, 42, 0, now).unwrap_err();
        assert!(gate.verify(two, 42, proof, now).is_err());
        assert!(gate.verify(one, 43, proof, now).is_err());
        assert!(gate.verify(one, 42, proof, now).is_ok());
        assert!(gate.verify(one, 42, proof, now + TTL).is_err());
        for nonce in 0..1500 {
            assert!(gate.verify(one, nonce, 0, now + TTL).is_err());
        }
        assert_eq!(gate.pending.len(), MAX_PENDING);
    }
}
