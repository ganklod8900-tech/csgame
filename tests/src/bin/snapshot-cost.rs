//! Isolate the cost of producing ten observer-specific snapshots. The
//! optional dump contains length-prefixed wire states for a byte comparison.
use anyhow::{Context, Result, ensure};
use bw_shared::{Level, replay::Reader, wire::Snapshot};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
    time::Instant,
};
use tide_net::{History, MAX_PACKET};

fn summarize(mut data: Vec<u64>) -> Value {
    data.sort_unstable();
    let percentile = |p: usize| data[(data.len() - 1) * p / 100] as f64 / 1000.;
    json!({
        "mean":data.iter().sum::<u64>() as f64 / (1000.*data.len() as f64),
        "p50":percentile(50),"p95":percentile(95),"p99":percentile(99),"max":percentile(100)
    })
}
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let filename = args
        .next()
        .context("snapshot-cost RECORD.replay [NEW_DUMP]")?;
    let mut output = args
        .next()
        .map(File::create_new)
        .transpose()?
        .map(BufWriter::new);
    let root = tide_core::asset_dir();
    let level = Level::load_at(&root, Reader::venue(Path::new(&filename), &root)?)?;
    let mut reader = Reader::open(Path::new(&filename), &level)?;
    let mode = reader.rules.mode;
    let count = reader.count();
    ensure!(count >= 16, "Need at least a second of recorded data");
    let mut sample = Vec::with_capacity(count);
    let mut packing = Vec::with_capacity(count);
    let mut total = Vec::with_capacity(count);
    let mut history: [History; 10] = Default::default();
    let mut packet = vec![0; MAX_PACKET];
    let mut recycled = Vec::new();
    let mut previous = 0;
    let (mut full, mut delta) = (0usize, 0usize);
    for i in 0..count {
        let frame = reader.at(i)?.frame;
        let start = Instant::now();
        let snapshots: [_; 10] = std::array::from_fn(|id| Snapshot::view(&frame, &level, mode, id));
        let middle = Instant::now();
        for (id, snapshot) in snapshots.iter().enumerate() {
            let update =
                history[id].snapshot(frame.tick, previous, snapshot, &mut packet, recycled)?;
            full += usize::from(update.length);
            delta += std::hint::black_box(&update).data.len();
            recycled = update.data;
        }
        let finish = Instant::now();
        sample.push((middle - start).as_nanos() as u64);
        packing.push((finish - middle).as_nanos() as u64);
        total.push((finish - start).as_nanos() as u64);
        if let Some(file) = &mut output {
            for observer in &history {
                let bytes = observer.get(frame.tick).context("Missing state")?;
                file.write_all(&(bytes.len() as u32).to_le_bytes())?;
                file.write_all(bytes)?;
            }
        }
        previous = frame.tick;
    }
    if let Some(file) = &mut output {
        file.flush()?
    }
    println!(
        "{}",
        json!({
            "frames":count,"hz":reader.rules.hz,"snapshots":count*10,
            "full_bytes":full,"delta_bytes":delta,"capture_us":summarize(sample),
            "packing_us":summarize(packing),"combined_us":summarize(total)
        })
    );
    Ok(())
}
