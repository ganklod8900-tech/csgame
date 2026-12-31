use anyhow::{Context, Result};
use breakwater_server::{Config, Host};
use bw_bots::Difficulty;
use std::net::UdpSocket;
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_ansi(false)
        .init();
    let mut config = Config::default();
    let mut metrics_path: Option<std::path::PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .with_context(|| format!("Missing value after {arg}"))
        };
        match arg.as_str() {
            "--version" | "-V" => {
                println!(
                    "breakwater-server {} / protocol {}",
                    env!("CARGO_PKG_VERSION"),
                    bw_shared::wire::VERSION
                );
                return Ok(());
            }
            "--config" => config = serde_json::from_slice(&std::fs::read(value()?)?)?,
            "--map" => config.map = value()?.parse()?,
            "--bind" => config.bind = value()?.parse()?,
            "--name" => config.name = value()?,
            "--tickrate" => config.rules.hz = value()?.parse()?,
            "--mode" => config.rules.mode = value()?.parse()?,
            "--no-bots" => config.bots = false,
            "--difficulty" => {
                config.difficulty = match value()?.as_str() {
                    "recruit" => Difficulty::Recruit,
                    "operator" => Difficulty::Operator,
                    "veteran" => Difficulty::Veteran,
                    _ => anyhow::bail!("Expected recruit, operator or veteran"),
                }
            }
            "--record" => config.record = Some(value()?.into()),
            "--reports" => config.reports = value()?.into(),
            "--wait" => config.wait_for_players = value()?.parse()?,
            "--once" => config.once = true,
            "--receive-worker" => config.receive_worker = true,
            "--metrics" => metrics_path = Some(value()?.into()),
            "--ticks" => config.stop_after = Some(value()?.parse()?),
            "--buy" => config.rules.buy = value()?.parse()?,
            "--round" => config.rules.live = value()?.parse()?,
            "--write-config" => {
                tide_core::atomic_save(std::path::Path::new(&value()?), &config)?;
                return Ok(());
            }
            "--help" => {
                println!(
                    "breakwater-server [--version] [--config FILE] [--map caldera|fjell] [--bind IP:PORT] [--tickrate 64|128] [--mode relay|dm|tdm] [--wait N] [--no-bots] [--difficulty recruit|operator|veteran] [--record FILE] [--reports FILE] [--once] [--ticks N] [--metrics FILE] [--receive-worker] [--write-config FILE]"
                );
                return Ok(());
            }
            _ => anyhow::bail!("Unknown server option {arg}"),
        }
    }
    if let Some(path) = &metrics_path {
        anyhow::ensure!(
            config.record.as_ref() != Some(path) && path != &config.reports,
            "Server metrics, recording and reports require distinct paths"
        );
    }
    let socket = UdpSocket::bind(config.bind)?;
    let metrics = Host::new(config, &tide_core::asset_dir())?
        .serve(socket)
        .await?;
    if let Some(path) = metrics_path {
        tide_core::atomic_save(&path, &metrics)?;
    }
    Ok(())
}
