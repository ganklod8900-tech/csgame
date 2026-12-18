//! Seekable match recordings. Each independently checksummed frame can start playback.
use super::*;
use crate::{arena::Frame, wire::content_id};
use anyhow::Context;
use bw_modes::Rules;
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample {
    pub frame: Frame,
    pub events: Vec<Event>,
}
#[derive(Serialize, Deserialize)]
struct Header {
    version: u32,
    content: u32,
    rules: Rules,
}
// Independent of the live transport handshake version.
const FORMAT: u32 = 7;
fn write_record<T: Serialize>(writer: &mut impl Write, record: &T) -> Result<()> {
    let value = tide_net::pack(record)?;
    writer.write_all(&(value.len() as u32).to_le_bytes())?;
    writer.write_all(&tide_net::fingerprint(&value).to_le_bytes())?;
    writer.write_all(&value)?;
    Ok(())
}
fn read_record<T: serde::de::DeserializeOwned>(reader: &mut impl Read) -> Result<T> {
    let mut header = [0u8; 8];
    reader.read_exact(&mut header)?;
    let n = u32::from_le_bytes(header[..4].try_into()?) as usize;
    ensure!(n <= tide_net::MAX_PACKET, "Invalid replay length");
    let mut b = vec![0; n];
    reader.read_exact(&mut b)?;
    ensure!(
        tide_net::fingerprint(&b).to_le_bytes() == header[4..],
        "Bad replay frame checksum"
    );
    tide_net::unpack(&b)
}
pub struct Writer {
    out: BufWriter<File>,
    pending: Vec<Event>,
    every: u32,
}
impl Writer {
    pub fn create(path: &Path, rules: Rules, l: &Level) -> Result<Self> {
        let mut out = BufWriter::new(File::create(path)?);
        out.write_all(b"TIDEPLAY")?;
        write_record(
            &mut out,
            &Header {
                version: FORMAT,
                content: content_id(l),
                rules,
            },
        )?;
        Ok(Self {
            out,
            pending: vec![],
            every: (rules.hz / 16) as u32,
        })
    }
    pub fn tick(&mut self, frame: &Frame, events: &[Event]) -> Result<()> {
        self.pending.extend_from_slice(events);
        self.pending.truncate(96);
        if frame.tick == 1
            || frame.tick.is_multiple_of(self.every)
            || frame.status.phase == bw_modes::Phase::Final
        {
            write_record(&mut self.out, &(frame, &self.pending))?;
            self.pending.clear();
            if frame.tick.is_multiple_of(self.every * 16) {
                self.out.flush()?
            }
        }
        Ok(())
    }
    pub fn flush(&mut self) -> Result<()> {
        self.out.flush()?;
        Ok(())
    }
}
pub struct Reader {
    input: BufReader<File>,
    pub rules: Rules,
    offsets: Vec<u64>,
    catalog: Catalog,
}
impl Reader {
    pub fn open(path: &Path, l: &Level) -> Result<Self> {
        let mut input = BufReader::new(File::open(path)?);
        let mut magic = [0; 8];
        input.read_exact(&mut magic)?;
        ensure!(&magic == b"TIDEPLAY", "Unknown recording");
        let head: Header = read_record(&mut input)?;
        ensure!(
            head.version == FORMAT && head.content == content_id(l),
            "Recording requires matching game data"
        );
        let mut offsets = vec![];
        let end = input.get_ref().metadata()?.len();
        loop {
            let start = input.stream_position()?;
            if start + 8 > end {
                break;
            }
            let mut b = [0u8; 4];
            input.read_exact(&mut b)?;
            let n = u32::from_le_bytes(b);
            ensure!(
                n > 0 && n <= tide_net::MAX_PACKET as u32,
                "Corrupt recording"
            );
            if start + 8 + u64::from(n) > end {
                break;
            }
            offsets.push(start);
            input.seek_relative(i64::from(n) + 4)?;
        }
        ensure!(!offsets.is_empty(), "Empty recording");
        Ok(Self {
            input,
            rules: head.rules.validate()?,
            offsets,
            catalog: l.catalog.clone(),
        })
    }
    pub fn count(&self) -> usize {
        self.offsets.len()
    }
    pub fn at(&mut self, i: usize) -> Result<Sample> {
        self.input.seek(SeekFrom::Start(
            *self.offsets.get(i).context("End of replay")?,
        ))?;
        let sample: Sample = read_record(&mut self.input)?;
        ensure!(
            sample
                .frame
                .players
                .iter()
                .enumerate()
                .all(|(i, p)| p.valid_for(i as u8, &self.catalog))
                && validation::status(&sample.frame.status)
                && sample.frame.objects.valid()
                && sample.events.len() <= 96
                && sample.events.iter().all(Event::valid),
            "Invalid replay state"
        );
        Ok(sample)
    }
}
