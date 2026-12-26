//! Live front end. Discovery is opt-in and runs off the render thread.
mod armory;
use crate::{Prefs, content::Assets, ui::*};
use bw_bots::Difficulty;
use bw_modes::{Mode, Rules};
use bw_session::{MatchKind, connection::probe};
use bw_shared::{
    Level, Objects, Venue,
    wire::{self, ServerInfo},
};
use bw_weapons::Kind;
use egui::*;
use glam::{Mat4, Quat, Vec3};
use std::sync::Arc;
use std::{net::SocketAddr, path::PathBuf, sync::mpsc, time::Duration};
use tide_animation::{Pose, Sample};
use tide_core::{Camera, Look};
use tide_renderer::{Draw, Graphics, PointLight, Scene};

#[derive(Default, PartialEq, Eq, Copy, Clone, Hash)]
pub enum Tab {
    #[default]
    Start,
    Drills,
    Match,
    Servers,
    Collection,
    Records,
    Options,
}
pub enum Choice {
    Range(Kind),
    Practice,
    Select(Venue),
    Join(MatchKind, Venue),
    Record(PathBuf),
    Quit,
}
type Found = Vec<(SocketAddr, ServerInfo, u32, Option<Venue>)>;

fn installed(addresses: &[SocketAddr], timeout: Duration) -> anyhow::Result<Found> {
    let discovered = probe(addresses, timeout)?;
    let root = tide_core::asset_dir();
    // Hash only installed data, once per scan, on the discovery worker.
    let known = Venue::ALL.map(|venue| {
        Level::load_at(&root, venue)
            .ok()
            .map(|l| (wire::content_id(&l), venue))
    });
    Ok(discovered
        .into_iter()
        .map(|(addr, info, ms)| {
            let venue = known.iter().flatten().find_map(|&(key, venue)| {
                (key == info.content && info.version == wire::VERSION).then_some(venue)
            });
            (addr, info, ms, venue)
        })
        .collect())
}

pub fn venue_at(addr: SocketAddr) -> Option<Venue> {
    installed(&[addr], Duration::from_millis(240))
        .ok()?
        .into_iter()
        .find(|x| x.0 == addr)?
        .3
}

fn venue_select(ui: &mut Ui, active: Venue, next: &mut Option<Choice>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Карта").color(DIM));
        for venue in Venue::ALL {
            if ui
                .selectable_label(active == venue, venue.title())
                .clicked()
            {
                *next = Some(Choice::Select(venue));
            }
        }
    });
}
pub struct Front {
    pub tab: Tab,
    pub drills: crate::training::Selection,
    pub message: String,
    found: Found,
    pending: Option<mpsc::Receiver<anyhow::Result<Found>>>,
    quick: bool,
    files: Vec<PathBuf>,
    armory: armory::Armory,
    pub faction: usize,
    pose: Option<Arc<Pose>>,
}
impl Default for Front {
    fn default() -> Self {
        Self {
            tab: Tab::Start,
            drills: Default::default(),
            message: String::new(),
            found: Vec::new(),
            pending: None,
            quick: false,
            files: Vec::new(),
            armory: Default::default(),
            faction: 0,
            pose: None,
        }
    }
}
fn slider_label(ui: &mut Ui, name: &str) {
    ui.label(RichText::new(name).size(12.).color(DIM));
}
pub(crate) fn action(ui: &mut Ui, name: &str, tag: &str, primary: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), if primary { 54. } else { 43. }),
        Sense::click(),
    );
    let p = ui.painter();
    let hot = response.hovered() || response.has_focus();
    let bg = if hot {
        PAPER
    } else if primary {
        MINT
    } else {
        Color32::from_rgba_unmultiplied(39, 64, 75, 175)
    };
    p.rect_filled(rect, 2., bg);
    let fg = if primary || hot { INK } else { PAPER };
    text(
        p,
        rect.left_center() + vec2(18., 0.),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(if primary { 18. } else { 16. }),
        fg,
    );
    text(
        p,
        rect.right_center() - vec2(16., 0.),
        Align2::RIGHT_CENTER,
        tag,
        mono(12.),
        if primary || hot { INK } else { MINT },
    );
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
fn fade(p: &Painter, r: Rect) {
    let mut mesh = Mesh::default();
    for (u, a) in [(0., 255), (0.26, 247), (0.46, 204), (0.68, 0), (1., 0)] {
        let x = r.left() + r.width() * u;
        mesh.colored_vertex(pos2(x, r.top()), glass(a));
        mesh.colored_vertex(pos2(x, r.bottom()), glass(a));
    }
    for j in 0..4 {
        let i = j * 2;
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 3, i + 2);
    }
    p.add(mesh);
    let mut mesh = Mesh::default();
    for (v, a) in [(0.72, 0), (1., 233)] {
        let y = r.top() + r.height() * v;
        mesh.colored_vertex(pos2(r.left(), y), glass(a));
        mesh.colored_vertex(pos2(r.right(), y), glass(a));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(mesh);
}
impl Front {
    pub fn back(&mut self) {
        self.tab = Tab::Start;
        self.message.clear();
        self.quick = false;
        self.pending = None;
    }
    fn records(&mut self) {
        self.tab = Tab::Records;
        self.files.clear();
        for dir in ["replays", "user/replays", ".run"] {
            if let Ok(rd) = std::fs::read_dir(dir) {
                self.files.extend(
                    rd.flatten()
                        .map(|v| v.path())
                        .filter(|v| v.extension().is_some_and(|x| x == "replay") && v.is_file()),
                );
            }
        }
        self.files.sort_by_cached_key(|v| {
            std::cmp::Reverse(v.metadata().and_then(|m| m.modified()).ok())
        });
    }
    fn discover(&mut self, address: &str, quick: bool) {
        self.quick = quick;
        self.message.clear();
        self.tab = Tab::Servers;
        let mut addresses = vec![
            SocketAddr::from(([127, 0, 0, 1], wire::PORT)),
            SocketAddr::from(([255, 255, 255, 255], wire::PORT)),
        ];
        if let Ok(custom) = address.parse::<SocketAddr>()
            && !addresses.contains(&custom)
        {
            addresses.push(custom);
        }
        self.scan(addresses, None);
    }
    fn scan(&mut self, addresses: Vec<SocketAddr>, direct: Option<SocketAddr>) {
        let (tx, rx) = mpsc::sync_channel(1);
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(
                installed(&addresses, Duration::from_millis(480)).map(|mut list| {
                    if let Some(target) = direct {
                        list.retain(|x| x.0 == target);
                    }
                    list
                }),
            );
        });
    }
    pub fn scene(
        &mut self,
        g: &Graphics,
        a: &Assets,
        level: &Level,
        t: f32,
        dt: f32,
    ) -> Scene<'static> {
        let show = self.tab == Tab::Collection;
        let equipped = show && self.armory.operator;
        if show {
            self.armory.advance(dt, level);
        }
        let d = if equipped {
            2.15
        } else if show {
            1.65
        } else {
            1.92
        };
        let spawn = level.world.map.spawns.iter().find(|s| s.side == 0).unwrap();
        let turn = Quat::from_rotation_y(-spawn.yaw);
        let cam = Camera {
            eye: spawn.center + turn * Vec3::new(-0.64, 1.259, -0.07),
            look: Look {
                yaw: spawn.yaw + 0.055,
                pitch: 0.023,
            },
            fov_y: 38_f32.to_radians(),
        };
        let mut scene = Scene::new(cam, t);
        a.world(&mut scene, level, &Objects::default());
        let orbit = cam.look.rotation();
        let offset = (d * (cam.fov_y * 0.5).tan())
            * g.aspect()
            * if equipped {
                0.526
            } else if show {
                0.435
            } else {
                0.532
            };
        let spot = cam.eye + orbit * Vec3::new(offset, 0., -d);
        if equipped {
            self.armory
                .outfit(&mut scene, g, a, self.faction, spot, &mut self.pose);
        } else if show {
            let (scale, center) = [
                (1.14, 0.15),
                (3.1, 0.082),
                (0.987, 0.25),
                (1.47, 0.105),
                (1.05, 0.24),
                (2.7, 0.096),
                (3.6, 0.03),
                (3.6, 0.03),
            ][self.armory.selection.index()];
            let rot = orbit
                * Quat::from_rotation_z(0.18)
                * Quat::from_rotation_y(1.38 + self.armory.rotation + t.sin() * 0.14);
            let model = Mat4::from_scale_rotation_translation(
                Vec3::splat(scale * (g.aspect() * 0.51).min(0.90)),
                rot,
                spot,
            ) * Mat4::from_translation(Vec3::Z * center);
            scene.draws.push(Draw::new(
                a.weapons[self.armory.selection.index()][1],
                model,
            ));
        } else {
            let root = Mat4::from_rotation_translation(
                turn * Quat::from_rotation_y(2.43 + 0.042 * (t * 0.38).sin()),
                spot.with_y(0.),
            );
            let body = a.operators[self.faction][0];
            let blend = Sample::repeat("Idle", t);
            let rig = g.rig(body);
            let gun = a.weapons[if self.faction == 0 { 0 } else { 3 }][1];
            let pose = crate::content::animated(&mut self.pose, rig, blend.into(), root);
            let grip = crate::content::mount(Arc::make_mut(pose), rig, root, g.rig(gun), 0., 1.);
            scene.draws.push(Draw::new(body, root).posed(pose));
            if let Some(grip) = grip {
                scene.draws.push(Draw::new(gun, grip));
            }
        }
        scene.lights.extend([
            PointLight {
                center: spot + turn * Vec3::new(0.65, 0.42, 0.8),
                color: Vec3::new(1.1, 1.5, 1.75),
                radius: 2.9,
            },
            PointLight {
                center: spot + turn * Vec3::new(-0.8, 0.46, -0.56),
                color: Vec3::new(0.04, 2.4, 2.3),
                radius: 2.55,
            },
        ]);
        scene
    }
    pub fn panel(&mut self, ctx: &Context, prefs: &mut Prefs, level: &Level) -> Option<Choice> {
        let mut next = None;
        if let Some(rx) = &self.pending
            && let Ok(reply) = rx.try_recv()
        {
            self.pending = None;
            match reply {
                Ok(list) => {
                    self.found = list;
                    if self.quick && self.tab == Tab::Servers {
                        if let Some((addr, _, _, Some(venue))) = self
                            .found
                            .iter()
                            .find(|(_, s, _, m)| m.is_some() && s.humans < s.capacity)
                        {
                            next = Some(Choice::Join(MatchKind::Remote(*addr), *venue));
                        } else {
                            self.message = "Свободных совместимых серверов в сети нет".into();
                        }
                    } else if self.found.is_empty() && self.tab == Tab::Servers {
                        self.message = "Серверы не ответили. Укажите IP и порт вручную.".into();
                    }
                }
                Err(e) => self.message = e.to_string(),
            }
        }
        CentralPanel::default().frame(Frame::NONE).show(ctx,|ui|{
            let r=ui.max_rect();
            let p=ui.painter().clone();
            fade(&p,r);
            let x=r.left()+r.width()*0.058;
            let y=r.top()+r.height()*0.071;
            let w=(r.width()*0.335).clamp(308.,462.);
            logo(&p,pos2(x,y),29.,MINT);
            let mountain=level.venue==Venue::Fjell;
            text(&p,pos2(x+44.,y+12.),Align2::LEFT_CENTER,if mountain{"T I D E    /    1 2"}else{"T I D E    /    0 7"},mono(13.),MINT);
            let bottom=r.bottom()-r.height()*0.059;
            let right=r.right()-r.width()*0.046;
            let inventory=self.tab==Tab::Collection;
            if !inventory {
                let rc=Rect::from_min_size(pos2(right-173.,bottom-47.),vec2(173.,54.));
                let act=ui.interact(rc,Id::new("squad"),Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                if act.clicked(){self.faction^=1;}
                text(&p,rc.right_top(),Align2::RIGHT_TOP,if self.faction==0{"SOUNDER    /    01"}else{"CINDER    /    02"},title(26.),if act.hovered(){PAPER}else if self.faction==0{MINT}else{ORANGE});
                text(&p,rc.right_bottom(),Align2::RIGHT_BOTTOM,"Сменить отряд   ↔",FontId::proportional(12.),PAPER);
            }else{
                self.armory.panel(ui,Rect::from_min_max(pos2(x+w+22.,y),pos2(right,bottom)),&mut self.faction,&level.catalog[self.armory.selection]);
            }
            let start=self.tab==Tab::Start;
            let a=if start{(r.height()*0.134).min(w*0.25)}else{46.};
            let ty=y+if start{r.height()*0.063}else{34.};
            let heading=match self.tab {
                Tab::Start=>"BREAKWATER",
                Tab::Match=>"Локальный матч",
                Tab::Drills=>"Упражнения    /    08",
                Tab::Options=>"Настройки",
                Tab::Servers=>"Серверы",
                Tab::Collection=>"Арсенал",
                Tab::Records=>"Записи матчей"
            };
            text(&p,pos2(x-2.,ty),Align2::LEFT_TOP,heading,if start{title(a)}else{FontId::proportional(31.)},PAPER);
            let top=if start{ty+a+34.}else{ty+58.};
            if start{
                p.rect_filled(Rect::from_min_size(pos2(x,top-14.),vec2(30.,2.)),0.,ORANGE);
                text(&p,pos2(x+41.,top-14.),Align2::LEFT_CENTER,if mountain {"FJELL  12    /    ГОРНАЯ СТАНЦИЯ"}else{"CALDERA  07    /    ПРИБРЕЖНАЯ СТАНЦИЯ"},mono(12.),DIM);
                let area=Rect::from_min_size(pos2(right-178.,y-4.),vec2(178.,53.));
                let response=ui.interact(area,Id::new("venue"),Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                block(&p,area,glass(if response.hovered(){234}else{197}));
                block(&p,Rect::from_min_size(area.min,vec2(3.,area.height())),if mountain{ORANGE}else{MINT});
                text(&p,area.left_top()+vec2(15.,9.),Align2::LEFT_TOP,"Сменить карту",FontId::proportional(12.),DIM);
                text(&p,area.left_bottom()+vec2(15.,-5.),Align2::LEFT_BOTTOM,level.venue.title().to_uppercase(),title(21.),PAPER);
                text(&p,area.right_center()-vec2(15.,0.),Align2::RIGHT_CENTER,"↔",FontId::proportional(22.),if response.hovered(){PAPER}else{MINT});
                if response.clicked(){next=Some(Choice::Select(if mountain{Venue::Caldera}else{Venue::Fjell}));}
            }else if ui.put(Rect::from_min_size(pos2(x+w-82.,y-4.),vec2(82.,29.)),Button::new("Назад")).clicked(){
                self.back();
            }
            let left_width=if matches!(self.tab,Tab::Servers|Tab::Options){w.max(498.)}else{w};
            let rect=Rect::from_min_max(pos2(x,top+if start{15.}else{0.}),pos2(x+left_width,bottom-27.));
            if !start && matches!(self.tab,Tab::Servers|Tab::Options|Tab::Match|Tab::Records|Tab::Drills){
                block(&p,rect.expand(13.),glass(220));
            }
            ui.scope_builder(UiBuilder::new().max_rect(rect),|ui|{
                if self.tab == Tab::Options {
                    settings_tabs(ui, prefs);
                }
                let section = (self.tab == Tab::Options).then_some(prefs.settings_tab);
                ScrollArea::vertical().id_salt((self.tab,section)).auto_shrink([false,false]).show(ui,|ui|{
                    match self.tab {
                        Tab::Start=>{
                            if action(ui,"Матч с ботами","5 × 5    ›",true){self.tab=Tab::Match}
                            if action(ui,"Сетевая игра","LAN   /   IP",false){self.tab=Tab::Servers;}
                            ui.horizontal(|ui|{
                                let half=(ui.available_width()-ui.spacing().item_spacing.x)*0.5;
                                ui.allocate_ui_with_layout(vec2(half,43.),Layout::top_down(Align::Min),|ui|{
                                    if action(ui,"Полигон",if mountain {"12"}else{"07"},false){next=Some(Choice::Range(Kind::Rifle))}
                                });
                                ui.allocate_ui_with_layout(vec2(half,43.),Layout::top_down(Align::Min),|ui|{
                                    if action(ui,"Упражнения","08",false){self.tab=Tab::Drills;}
                                });
                            });
                            if action(ui,"Арсенал","08",false){self.tab=Tab::Collection;}
                            if action(ui,"Повторы","REPLAY",false){self.records();}
                            ui.add_space(6.);
                            ui.horizontal(|ui|{
                                if ui.button("Настройки").clicked(){self.tab=Tab::Options;}
                                if ui.button("Выход").clicked(){next=Some(Choice::Quit);}
                            });
                        }
                        Tab::Drills=>{
                            if self.drills.panel(ui,level){next=Some(Choice::Practice);}
                        }
                        Tab::Match=>{
                            ui.horizontal(|ui|{
                                ui.label("Позывной");
                                ui.add(TextEdit::singleline(&mut prefs.name).char_limit(18).desired_width(170.));
                            });
                            venue_select(ui,level.venue,&mut next);
                            slider_label(ui,"РЕЖИМ");
                            ui.horizontal_wrapped(|ui|{
                                ui.selectable_value(&mut prefs.rules.mode,Mode::Relay,"Реле 5×5");
                                ui.selectable_value(&mut prefs.rules.mode,Mode::TeamDeathmatch,"Командный бой");
                                ui.selectable_value(&mut prefs.rules.mode,Mode::Deathmatch,"Все против всех");
                            });
                            ui.label(match prefs.rules.mode{
                                Mode::Relay=>"Атака ставит реле на A или B. Защита его отключает. Удерживайте E в зоне цели.",
                                Mode::TeamDeathmatch=>"Сражайтесь с командой соперника до лимита очков.",
                                _=>"Каждый сам за себя. После гибели игрок возвращается в бой.",
                            });
                            slider_label(ui,"СЛОЖНОСТЬ БОТОВ");
                            ui.horizontal_wrapped(|ui|{
                                ui.selectable_value(&mut prefs.difficulty,Difficulty::Recruit,"Новичок");
                                ui.selectable_value(&mut prefs.difficulty,Difficulty::Operator,"Оператор");
                                ui.selectable_value(&mut prefs.difficulty,Difficulty::Veteran,"Ветеран");
                            });
                            ui.horizontal(|ui|{
                                ui.selectable_value(&mut prefs.rules.hz,64,"64 Гц");
                                ui.selectable_value(&mut prefs.rules.hz,128,"128 Гц");
                                if prefs.rules.mode!=Mode::Deathmatch{ui.checkbox(&mut prefs.rules.friendly_fire,"Огонь по своим");}
                            });
                            ui.collapsing("Правила матча",|ui|{
                                let m=&mut prefs.rules;
                                ui.add(Slider::new(&mut m.live,20.0..=900.0).text("Время, с"));
                                ui.add(Slider::new(&mut m.speed,0.6..=1.4).text("Скорость"));
                                if m.mode==Mode::Relay {
                                    ui.add(Slider::new(&mut m.buy,1.0..=60.0).text("Закупка, с"));
                                    ui.add(Slider::new(&mut m.half,1..=15).text("Раундов в половине"));
                                    ui.add(Slider::new(&mut m.fuse,12.0..=90.0).text("До срабатывания, с"));
                                }else{ui.add(Slider::new(&mut m.limit,5..=180).text("Очки"));}
                                if ui.button("Сбросить").clicked(){*m=Rules{mode:m.mode,..Default::default()}}
                            });
                            if action(ui,"Начать матч",if mountain{"FJELL  12"}else{"CALDERA  07"},true){next=Some(Choice::Join(MatchKind::Local(prefs.rules,prefs.difficulty,self.faction),level.venue))}
                        }
                        Tab::Servers=>{
                            ui.horizontal(|ui|{
                                ui.label("Позывной");
                                ui.add(TextEdit::singleline(&mut prefs.name).char_limit(18).desired_width(195.));
                            });
                            ui.horizontal(|ui|{
                                ui.add(TextEdit::singleline(&mut prefs.endpoint).desired_width(178.).char_limit(56).hint_text("IP:порт"));
                                if ui.add_enabled(self.pending.is_none(),Button::new("Подключиться")).clicked(){
                                    if let Ok(addr)=prefs.endpoint.trim().parse(){
                                        self.message.clear();
                                        self.quick=true;
                                        self.scan(vec![addr],Some(addr));
                                    }else{self.message="Введите адрес в формате 127.0.0.1:29370".into();}
                                }
                            });
                            ui.separator();
                            ui.add_enabled_ui(self.pending.is_none(),|ui|{
                                ui.horizontal_wrapped(|ui|{
                                    if ui.button("Найти в локальной сети").clicked(){self.discover(&prefs.endpoint,false)}
                                    if ui.button("Быстрый матч").clicked(){self.discover(&prefs.endpoint,true)}
                                });
                            });
                            if self.pending.is_some(){ui.spinner();}
                            ui.label(RichText::new("Поиск в локальной сети и по указанному адресу. Быстрый матч выбирает доступный сервер с наименьшей задержкой.").color(DIM));
                            for (addr,info,ping,venue) in &self.found{
                                ui.separator();
                                let compatible=venue.is_some();
                                ui.horizontal(|ui|{
                                    if ui.add_enabled(compatible&&info.humans<info.capacity,Button::new("Войти")).clicked(){prefs.endpoint=addr.to_string();next=Some(Choice::Join(MatchKind::Remote(*addr),venue.unwrap()))}
                                    ui.label(format!("{}  ·  {} / {}  ·  {} Гц  ·  {} мс",wire::clean(&info.name,32),info.humans,info.capacity,info.hz,ping));
                                });
                                ui.label(format!("{}   /   {:?}   /   {}  {}",addr,info.mode,wire::clean(&info.map,20),if compatible{""}else{"Другой набор данных"}));
                            }
                        }
                        Tab::Options=>quality(ui,prefs),
                        Tab::Records=>{
                            ui.label("Записи выделенного сервера из папки replays");
                            if ui.button("Обновить").clicked(){self.records();}
                            for file in &self.files {
                                if ui.button(file.file_name().unwrap().to_string_lossy()).clicked(){next=Some(Choice::Record(file.clone()))}
                            }
                        }
                        Tab::Collection=>{
                            for spec in &level.catalog.0 {
                                if action(ui,&spec.name,&format!("{:02}",spec.kind.index()+1),self.armory.selection==spec.kind){
                                    self.armory.select(spec.kind);
                                }
                            }
                            if ui.button("Испытать на полигоне").clicked(){next=Some(Choice::Range(self.armory.selection))}
                        }
                    }
                });
            });
            let warning = if self.message.is_empty() {
                prefs.temporary
            } else {
                Some(self.message.as_str())
            };
            if let Some(message) = warning {
                let rc=Rect::from_min_size(pos2(x-6.,bottom-14.),vec2((r.width()*0.74).min(850.),30.));
                block(&p,rc,glass(245));
                text(&p,pos2(x,bottom),Align2::LEFT_CENTER,wire::clean(message,84),FontId::proportional(13.),ORANGE);
            } else {
                text(&p,pos2(x,bottom),Align2::LEFT_CENTER,if start{format!("{}    /    TIDE  ENGINE    v{}",prefs.name,env!("CARGO_PKG_VERSION"))}else{"ESC  /  Назад".to_string()},mono(12.),DIM);
            }
        });
        next
    }
}
