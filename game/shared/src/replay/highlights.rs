//! Background review index for existing version 7 recordings. Offsets are
//! shared with playback, but each reader owns its file cursor and read buffer.
use super::*;
use bw_modes::{Phase, Reason};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

#[derive(Debug, Clone)]
pub enum KeyMoment {
    Round {
        attack: u8,
    },
    Kill {
        attacker: String,
        victim: String,
        weapon: Kind,
        head: bool,
    },
    Plant {
        site: u8,
    },
    Defuse {
        site: u8,
    },
    Result {
        score: [u16; 2],
        reason: Option<Reason>,
    },
}

#[derive(Debug, Clone)]
pub struct Highlight {
    pub round: u16,
    pub time: f32,
    pub start: f32,
    pub camera: Option<usize>,
    pub event: KeyMoment,
}
const MAX_EVENTS: usize = 65_536;

impl Reader {
    /// Review uses the same 16 sample/s presentation clock as Timeline.
    pub fn highlights(&mut self, cancelled: impl Fn() -> bool) -> Result<Vec<Highlight>> {
        let mut markers = Vec::new();
        let mut last = None;
        let mut actor = None;
        let mut round_time = 0.;
        for i in 0..self.count() {
            if i.is_multiple_of(32) && cancelled() {
                anyhow::bail!("Replay closed");
            }
            let Sample { frame, events } = self.at(i)?;
            let s = frame.status;
            let time = i as f32 / 16.;
            let round = s.round;
            let first = last.is_none_or(|(n, _)| n != round);
            if first {
                round_time = time;
                actor = None;
            }
            let mut mark = |event: KeyMoment, camera: Option<usize>, lead: f32| {
                markers.push(Highlight {
                    round,
                    time,
                    start: (time - lead).max(round_time),
                    camera,
                    event,
                })
            };
            if first {
                mark(KeyMoment::Round { attack: s.attack }, None, 0.);
            }
            for e in events {
                match e {
                    Event::Kill {
                        source,
                        victim,
                        kind,
                        head,
                    } => {
                        let name = |slot: u8| frame.players[slot as usize].name.clone();
                        mark(
                            KeyMoment::Kill {
                                attacker: name(source),
                                victim: name(victim),
                                weapon: kind,
                                head,
                            },
                            Some(source as usize),
                            2.5,
                        )
                    }
                    Event::Plant { .. } => mark(
                        KeyMoment::Plant { site: s.site },
                        actor,
                        self.rules.plant + 0.6,
                    ),
                    Event::Defuse { .. } => mark(
                        KeyMoment::Defuse { site: s.site },
                        actor,
                        self.rules.disarm + 0.6,
                    ),
                    _ => {}
                }
            }
            let resolved = matches!(s.phase, Phase::End | Phase::Final);
            if resolved && (first || !matches!(last, Some((_, Phase::End | Phase::Final)))) {
                mark(
                    KeyMoment::Result {
                        score: s.score,
                        reason: s.reason,
                    },
                    None,
                    2.,
                );
            }
            actor = s.actor.map(usize::from);
            last = Some((round, s.phase));
            ensure!(markers.len() <= MAX_EVENTS, "Too many highlights");
        }
        Ok(markers)
    }
}

pub struct IndexJob {
    cancelled: Arc<AtomicBool>,
    rx: mpsc::Receiver<Result<Vec<Highlight>>>,
}
impl IndexJob {
    pub fn poll(&self) -> Option<Result<Vec<Highlight>>> {
        match self.rx.try_recv() {
            Ok(data) => Some(data),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Err(anyhow::anyhow!("Replay indexing stopped")))
            }
        }
    }
}
impl Drop for IndexJob {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}
impl Timeline {
    pub fn index(&self, path: &Path) -> Result<IndexJob> {
        let mut reader = Reader {
            input: BufReader::new(File::open(path)?),
            rules: self.reader.rules,
            offsets: self.reader.offsets.clone(),
            next: None,
            catalog: self.reader.catalog.clone(),
        };
        let (tx, rx) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        tide_core::jobs::submit(move || {
            let data = reader.highlights(|| stop.load(Ordering::Acquire));
            let _ = tx.send(data);
        });
        Ok(IndexJob { cancelled, rx })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn objective_perspective_cuts_and_independent_seeking() -> Result<()> {
        let level = Level::load(Path::new("../../assets"))?;
        let rules = Rules::default();
        let mut f = arena::Arena::new(&level, rules).frame;
        let path =
            std::env::temp_dir().join(format!("tide-highlights-{}.replay", std::process::id()));
        {
            let mut writer = Writer::create(&path, rules, &level)?;
            for i in 0..160 {
                let mut events = vec![];
                f.tick = 4 * (i + 1);
                let s = &mut f.status;
                let pos = level.world.map.sites[0].center;
                match i {
                    2 => s.phase = Phase::Live,
                    30 => events.push(Event::Kill {
                        source: 4,
                        victim: 7,
                        kind: f.players[4].kit.kind(),
                        head: true,
                    }),
                    80 => s.actor = Some(1),
                    82 => {
                        s.actor = None;
                        s.phase = Phase::Armed;
                        s.device = Some(pos);
                        events.push(Event::Plant { pos });
                    }
                    115 => s.actor = Some(6),
                    120 => {
                        s.actor = None;
                        s.phase = Phase::End;
                        s.reason = Some(Reason::Disarmed);
                        s.score = [0, 1];
                        events.push(Event::Defuse { pos });
                    }
                    146 => {
                        s.round = 2;
                        s.phase = Phase::Buy;
                        s.device = None;
                        s.reason = None;
                    }
                    148 => events.push(Event::Kill {
                        source: 3,
                        victim: 6,
                        kind: f.players[3].kit.kind(),
                        head: false,
                    }),
                    _ => {}
                }
                writer.tick(&f, &events)?;
            }
            writer.flush()?;
        }
        let mut reader = Reader::open(&path, &level)?;
        assert!(reader.highlights(|| true).is_err());
        let index = reader.highlights(|| false)?;
        assert_eq!(index.len(), 7);
        assert_eq!(index[1].camera, Some(4));
        assert_eq!(index[2].camera, Some(1));
        assert_eq!(index[3].camera, Some(6));
        assert_eq!(index[4].time, 120. / 16.);
        assert_eq!(index[6].start, 146. / 16.);
        for sample in [159, 0, 1, 12, 13, 159, 21] {
            assert_eq!(reader.at(sample)?.frame.tick as usize, (sample + 1) * 4);
        }
        assert!(reader.at(160).is_err());
        drop(reader);
        std::fs::remove_file(path)?;
        Ok(())
    }
}
