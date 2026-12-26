//! Manage only processes started by this editor. Build output is collected
//! outside the event loop, with no command interpolation or shell access.
use anyhow::{Context, Result, ensure};
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
};
use tide_ui::Console;

fn binary(name: &str) -> Result<PathBuf> {
    let file =
        std::env::current_exe()?.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    ensure!(file.is_file(), "Сначала соберите {name}");
    Ok(file)
}
#[derive(Default)]
pub struct Tasks {
    venue: bw_shared::Venue,
    host: Option<Child>,
    build: Option<Receiver<String>>,
}
impl Tasks {
    pub fn new(venue: bw_shared::Venue) -> Self {
        Self {
            venue,
            host: None,
            build: None,
        }
    }
    pub fn running(&self) -> bool {
        self.host.is_some()
    }
    pub fn busy(&self) -> bool {
        self.build.is_some()
    }
    pub fn server(&mut self) -> Result<&'static str> {
        if let Some(mut c) = self.host.take() {
            if c.try_wait()?.is_none() {
                c.kill()?;
            }
            c.wait()?;
            Ok("Локальный сервер остановлен")
        } else {
            let p = Command::new(binary("breakwater-server")?)
                .args(["--map", self.venue.key(), "--bind", "127.0.0.1:29370"])
                .stdin(Stdio::null())
                .spawn()?;
            self.host = Some(p);
            Ok("Запуск сервера на 127.0.0.1:29370")
        }
    }
    pub fn client(&mut self) -> Result<()> {
        let mut cmd = Command::new(binary("breakwater")?);
        cmd.args(["--map", self.venue.key()]);
        if self.running() {
            cmd.args(["--connect", "127.0.0.1:29370"]);
        } else {
            cmd.arg("--range");
        }
        let mut client = cmd.spawn()?;
        std::thread::spawn(move || {
            let _ = client.wait();
        });
        Ok(())
    }
    pub fn start_build(&mut self, assets: bool) -> Result<()> {
        ensure!(!self.busy(), "Дождитесь завершения сборки");
        let mut cmd = if assets {
            Command::new(binary("asset-compiler")?)
        } else {
            ensure!(
                std::path::Path::new("Cargo.toml").is_file(),
                "Для сборки запустите редактор в корне проекта с исходниками"
            );
            let mut cmd = Command::new("cargo");
            cmd.args([
                "build",
                "--release",
                "--locked",
                "-p",
                "breakwater",
                "-p",
                "breakwater-server",
            ]);
            cmd
        };
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("compiler".into())
            .spawn(move || {
                let log = match cmd.output() {
                    Ok(data) => format!(
                        "{}\n{}\n{}",
                        String::from_utf8_lossy(&data.stdout),
                        String::from_utf8_lossy(&data.stderr),
                        data.status
                    ),
                    Err(e) => e.to_string(),
                };
                let _ = tx.send(log);
            })
            .context("build worker")?;
        self.build = Some(rx);
        Ok(())
    }
    pub fn poll(&mut self, log: &mut Console) {
        if let Some(job) = &self.build
            && let Ok(line) = job.try_recv()
        {
            log.log(line);
            self.build = None;
        }
        if let Some(child) = &mut self.host
            && let Ok(Some(code)) = child.try_wait()
        {
            log.log(format!("Сервер завершился  /  {code}"));
            self.host = None;
        }
    }
}
impl Drop for Tasks {
    fn drop(&mut self) {
        if self.running() {
            let _ = self.server();
        }
    }
}
