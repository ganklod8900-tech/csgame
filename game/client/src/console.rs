use super::*;
use tide_renderer::{Preset, Settings};
impl Game {
    pub(crate) fn command(&mut self, cmd: &str) {
        let result = self.dispatch(cmd);
        match result {
            Ok(response) => {
                self.console.log(response);
                self.save()
            }
            Err(e) => self.console.log(format!("Ошибка  /  {e}")),
        }
    }
    fn dispatch(&mut self, cmd: &str) -> Result<String> {
        let words = cmd.split_whitespace().collect::<Vec<_>>();
        let bound = |s: &str, min: f32, max: f32| -> Result<f32> {
            let x = s.parse()?;
            anyhow::ensure!(
                (min..=max).contains(&x),
                "Ожидается число от {min} до {max}"
            );
            Ok(x)
        };
        match words.as_slice(){
            ["help"]=>return Ok("stats   net   pos   reload   profile   disconnect   quit\nfov 54…96   sensitivity 0.1…7   volume 0…1   preset low   fullscreen".into()),
            ["net"]=>return Ok(self.view.as_ref().map(|v|format!("{:?}    {} Hz    tick {}\n{:?}",v.rules.mode,v.rules.hz,v.frame.tick,v.stats)).unwrap_or_else(||"Полигон".into())),
            ["pos"]=>{
                let pos=self.view.as_ref().map_or(self.range.player.body.feet,|v|v.frame.players[v.id].body.feet);
                return Ok(format!("{pos:.3?} / {:.3?}",self.look));
            }
            ["stats"]=>return Ok(format!("{}\n{:?}\n{:?}    jobs {}",self.g.adapter,self.profiler.summary(),self.g.stats,tide_core::jobs::pending())),
            ["fov",n]=>self.prefs.fov=bound(n,54.,96.)?,
            ["sensitivity",n]=>self.prefs.sensitivity=bound(n,0.1,7.)?,
            ["volume",n]=>self.prefs.audio.master=bound(n,0.,1.)?,
            ["profile"]=>self.prefs.profile = !self.prefs.profile,
            ["preset",p]=>self.prefs.graphics=Settings::preset(Preset::ALL.into_iter().find(|x|format!("{x:?}").eq_ignore_ascii_case(p)).context("Competitive Low Medium High Ultra")?),
            ["reload"]=>{
                anyhow::ensure!(self.live.is_none()&&self.replay.is_none(),"Только на полигоне");self.changes.force()
            }
            ["fullscreen"]=>self.prefs.fullscreen = !self.prefs.fullscreen,
            ["disconnect"]=>self.open(Page::Home),
            ["quit"]=>self.quit=true,
            _=>anyhow::bail!("Неизвестная команда. Введите help")
        }
        Ok("OK".into())
    }
}
