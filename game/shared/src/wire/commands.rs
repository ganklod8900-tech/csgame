//! The protocol permits at most six input samples, in ascending sequence order.
//! Keep them inline and retain the protocol 12 sequence length prefix.
use crate::Command;
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{Error as _, SeqAccess, Visitor},
};
use std::{collections::VecDeque, fmt};

const LIMIT: usize = 6;
const REDUNDANCY: usize = 4;
#[derive(Debug, Default, Clone)]
pub struct CommandBatch {
    slots: [Command; LIMIT],
    len: usize,
}

impl CommandBatch {
    pub fn recent(queue: &VecDeque<Command>) -> Self {
        let mut batch = Self::default();
        for &command in queue.iter().rev().take(REDUNDANCY).rev() {
            batch.slots[batch.len] = command;
            batch.len += 1;
        }
        batch
    }

    pub fn samples(&self) -> &[Command] {
        &self.slots[..self.len]
    }
}

impl Serialize for CommandBatch {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.samples().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for CommandBatch {
    fn deserialize<D: Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        struct Samples;
        impl<'de> Visitor<'de> for Samples {
            type Value = CommandBatch;
            fn expecting(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt.write_str("at most six input samples")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                if let Some(n) = seq.size_hint()
                    && n > LIMIT
                {
                    return Err(A::Error::invalid_length(n, &self));
                }
                let mut batch = CommandBatch::default();
                while let Some(sample) = seq.next_element()? {
                    let Some(slot) = batch.slots.get_mut(batch.len) else {
                        return Err(A::Error::invalid_length(batch.len + 1, &self));
                    };
                    *slot = sample;
                    batch.len += 1;
                }
                Ok(batch)
            }
        }
        decoder.deserialize_seq(Samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tide_net::{pack, unpack};

    #[test]
    fn same_wire_bytes_as_protocol_12_with_a_hard_bound() -> anyhow::Result<()> {
        let mut history = VecDeque::new();
        for seq in 0..=24 {
            if seq > 0 {
                history.push_back(Command {
                    seq,
                    interact: seq % 2 == 1,
                    ..Command::default()
                });
            }
            let old: Vec<_> = history.iter().rev().take(4).rev().copied().collect();
            let current = CommandBatch::recent(&history);
            assert_eq!(pack(&old)?, pack(&current)?);
            let decoded = unpack::<CommandBatch>(&pack(&old)?)?;
            assert_eq!(pack(&decoded)?, pack(&old)?);
            let all: Vec<_> = history.iter().copied().collect();
            assert_eq!(
                unpack::<CommandBatch>(&pack(&all)?).is_ok(),
                all.len() <= LIMIT
            );
        }
        Ok(())
    }
}
