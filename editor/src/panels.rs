use super::*;
use egui::{self, Align, Button, ComboBox, DragValue, Layout, RichText, ScrollArea, Slider, Ui};
use tide_physics::Surface;
use tide_scene::{KINDS, Kind};
use tide_ui::{DIM, INK, MINT, ORANGE, PAPER, logo, mono, title};
fn label(kind: Kind) -> &'static str {
    match kind {
        Kind::Solid => "Коллизии",
        Kind::Spawn => "Стартовые позиции",
        Kind::Site => "Зоны реле",
        Kind::Light => "Освещение",
        Kind::Target => "Мишени",
        Kind::Cover => "Укрытия",
        Kind::Prop => "Объекты",
        Kind::Ladder => "Лестницы",
    }
}
fn xyz(ui: &mut Ui, value: &mut Vec3) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        for (i, k) in ["X", "Y", "Z"].into_iter().enumerate() {
            changed |= ui
                .add(
                    DragValue::new(&mut value[i])
                        .speed(0.022)
                        .prefix(format!("{k} "))
                        .fixed_decimals(2),
                )
                .changed()
        }
    });
    changed
}
fn heading(ui: &mut Ui, name: &str) {
    ui.add_space(4.);
    ui.label(RichText::new(name).color(MINT).size(13.));
    ui.separator();
}

impl Studio {
    pub(crate) fn panels(&mut self, ctx: &egui::Context, cam: Camera) {
        egui::TopBottomPanel::top("commands")
            .exact_height(45.)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(28., 26.), egui::Sense::hover());
                    logo(ui.painter(), r.min, 25., MINT);
                    ui.label(RichText::new("TIDE").font(title(25.)).color(PAPER));
                    ui.label(RichText::new("STUDIO").font(mono(12.)).color(DIM));
                    ui.separator();
                    if ui
                        .button(if self.doc.dirty {
                            "Сохранить *"
                        } else {
                            "Сохранить"
                        })
                        .clicked()
                    {
                        self.action = Some(Action::Save);
                    }
                    if ui
                        .button("Отмена")
                        .on_hover_text("Отменить    Ctrl+Z")
                        .clicked()
                    {
                        self.action = Some(Action::Undo(false))
                    }
                    if ui
                        .button("Повтор")
                        .on_hover_text("Повторить    Ctrl+Y")
                        .clicked()
                    {
                        self.action = Some(Action::Undo(true))
                    }
                    ui.separator();
                    if ui
                        .add(Button::new(RichText::new("▶  Матч").color(INK)).fill(MINT))
                        .clicked()
                    {
                        self.action = Some(Action::Play)
                    }
                    if ui
                        .button(if self.play.as_ref().is_some_and(|x| x.paused) {
                            "Продолжить"
                        } else {
                            "Пауза"
                        })
                        .clicked()
                    {
                        self.action = Some(Action::Pause)
                    }
                    if ui.button("Стоп").clicked() {
                        self.action = Some(Action::Stop)
                    }
                    ui.separator();
                    if ui
                        .button(if self.tasks.running() {
                            "Остановить сервер"
                        } else {
                            "Сервер"
                        })
                        .clicked()
                    {
                        self.action = Some(Action::Host);
                    }
                    if ui.button("Клиент").clicked() {
                        self.action = Some(Action::Client);
                    }
                    ui.add_enabled_ui(!self.tasks.busy(), |ui| {
                        ui.menu_button("Сборка", |ui| {
                            if ui.button("Клиент и сервер").clicked() {
                                self.action = Some(Action::Build(false));
                                ui.close();
                            }
                            if ui.button("Ресурсы").clicked() {
                                self.action = Some(Action::Build(true));
                                ui.close();
                            }
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{:.1} FPS    {:>4} calls",
                                self.profiler.report.fps, self.stats.calls
                            ))
                            .font(mono(12.))
                            .color(MINT),
                        );
                    });
                });
            });
        egui::TopBottomPanel::top("tools")
            .exact_height(40.)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    for (t, n) in [
                        (Tool::Scene, "Сцена"),
                        (Tool::Assets, "Ресурсы"),
                        (Tool::Weapon, "Оружие"),
                        (Tool::Hitbox, "Хитбоксы"),
                        (Tool::Effects, "Частицы"),
                    ] {
                        if ui.selectable_label(self.tool == t, n).clicked() {
                            self.tool = t;
                            if t != Tool::Scene {
                                self.play = None;
                                self.follow = None;
                            }
                            if matches!(t, Tool::Hitbox | Tool::Weapon) {
                                let file = if t == Tool::Weapon {
                                    format!(
                                        "models/{}_world.glb",
                                        self.doc.data.weapons.0[self.weapon].model
                                    )
                                } else {
                                    "models/sounder.glb".into()
                                };
                                if let Some(i) = self.entries.iter().position(|e| e.file == file) {
                                    self.action = Some(Action::View(i));
                                }
                            }
                            if t == Tool::Effects {
                                self.action = Some(Action::Emit)
                            }
                        }
                    }
                    ui.separator();
                    if !self.inspecting() {
                        ui.checkbox(&mut self.overlay, "Маркеры");
                        ui.checkbox(&mut self.show_boxes, "Коллизии");
                        ui.checkbox(&mut self.navigation, "Навигация");
                        if ui.button("Пересчитать").clicked() {
                            self.action = Some(Action::Bake);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.toggle_value(&mut self.log_open, "Консоль");
                    });
                });
            });
        if self.log_open {
            egui::TopBottomPanel::bottom("output")
                .resizable(true)
                .default_height(104.)
                .min_height(75.)
                .show(ctx, |ui| {
                    if let Some(cmd) = self.console.show(ui, false) {
                        self.action = Some(Action::Command(cmd));
                    }
                });
        }
        egui::SidePanel::left("browser")
            .min_width(192.)
            .default_width(220.)
            .resizable(true)
            .show(ctx, |ui| {
                heading(
                    ui,
                    if self.inspecting() {
                        "БИБЛИОТЕКА"
                    } else {
                        "ИЕРАРХИЯ СЦЕНЫ"
                    },
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .hint_text("Поиск…")
                        .desired_width(f32::INFINITY),
                );
                ScrollArea::vertical()
                    .id_salt("items")
                    .show(ui, |ui| self.browser(ui));
            });
        egui::SidePanel::right("details")
            .min_width(248.)
            .default_width(275.)
            .resizable(true)
            .show(ctx, |ui| {
                ScrollArea::vertical().id_salt("properties").show(ui, |ui| {
                    heading(ui, "ИНСПЕКТОР");
                    match self.tool {
                        Tool::Scene => self.inspect_scene(ui),
                        Tool::Assets => self.materials(ui),
                        Tool::Weapon => self.weapon_ui(ui),
                        Tool::Hitbox => self.hitboxes(ui),
                        Tool::Effects => self.particles(ui),
                    }
                    if self.inspecting() {
                        self.animation(ui)
                    }
                    ui.add_space(9.);
                    self.performance(ui)
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| self.viewport(ui, cam));
        if self.confirm.is_some() {
            egui::Modal::new("confirm".into()).show(ctx, |ui| {
                ui.heading("Есть несохранённые изменения");
                ui.label("При продолжении изменения будут потеряны.");
                ui.horizontal(|ui| {
                    if ui.button("Отмена").clicked() {
                        self.confirm = None;
                    }
                    if ui.button("Продолжить без сохранения").clicked() {
                        self.action = self.confirm.take();
                    }
                });
            });
        }
    }
    fn browser(&mut self, ui: &mut Ui) {
        let filter = self.filter.to_lowercase();
        if self.tool == Tool::Weapon {
            for (i, gun) in self.doc.data.weapons.0.iter().enumerate() {
                if gun.name.to_lowercase().contains(&filter)
                    && ui.selectable_label(self.weapon == i, &gun.name).clicked()
                {
                    self.weapon = i;
                    if let Some(j) = self
                        .entries
                        .iter()
                        .position(|x| x.file == format!("models/{}_world.glb", gun.model))
                    {
                        self.action = Some(Action::View(j))
                    }
                }
            }
            if ui.button("Вид от первого лица").clicked() {
                let key = &self.doc.data.weapons.0[self.weapon].model;
                if let Some(j) = self
                    .entries
                    .iter()
                    .position(|x| x.file == format!("models/{key}.glb"))
                {
                    self.action = Some(Action::View(j))
                }
            }
        } else if self.inspecting() {
            ui.label(
                RichText::new(format!("{}   /   GLB", self.entries.len()))
                    .font(mono(12.))
                    .color(DIM),
            );
            for (i, e) in self.entries.iter().enumerate() {
                if self.tool == Tool::Hitbox
                    && !e.file.contains("cinder")
                    && !e.file.contains("sounder")
                {
                    continue;
                }
                let name = e
                    .file
                    .trim_start_matches("models/")
                    .trim_end_matches(".glb");
                if name.to_lowercase().contains(&filter)
                    && ui.selectable_label(i == self.preview.index, name).clicked()
                {
                    self.action = Some(Action::View(i));
                }
            }
        } else {
            let map = &self.doc.data.map;
            ui.label(RichText::new(&map.name).font(title(24.)).color(PAPER));
            for kind in KINDS {
                let title = label(kind);
                let count = kind.count(map);
                let matches = title.to_lowercase().contains(&filter)
                    || format!("{kind:?}").to_lowercase().contains(&filter);
                let entries = (0..count)
                    .map(|i| {
                        let name = match kind {
                            Kind::Site => format!("Relay  /  {}", if i == 0 { "A" } else { "B" }),
                            Kind::Spawn => format!(
                                "{}  /  {:02}",
                                if map.spawns[i].side == 0 {
                                    "Sounder"
                                } else {
                                    "Cinder"
                                },
                                i % 5 + 1
                            ),
                            Kind::Solid => format!("COL_{i:03}  ·  {:?}", map.solids[i].surface),
                            _ => format!("{kind:?}  /  {:02}", i + 1),
                        };
                        (i, name)
                    })
                    .filter(|(_, n)| matches || n.to_lowercase().contains(&filter))
                    .collect::<Vec<_>>();
                if !matches && entries.is_empty() {
                    continue;
                }
                egui::CollapsingHeader::new(format!("{title}   {count}"))
                    .id_salt(title)
                    .default_open(kind == Kind::Spawn || kind == Kind::Site)
                    .open(if filter.is_empty() { None } else { Some(true) })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        for (i, n) in entries {
                            let key = Node(kind, i);
                            let click = ui.selectable_label(self.pick == key, n);
                            if click.clicked() {
                                self.pick = key;
                            }
                            if click.double_clicked() {
                                self.action = Some(Action::Focus)
                            }
                        }
                    });
            }
        }
    }
    fn performance(&mut self, ui: &mut Ui) {
        let r = self.profiler.report;
        let ms = |x: Option<f32>| x.map_or("—".to_string(), |x| format!("{x:.2}"));
        heading(ui, "ПРОФАЙЛЕР");
        ui.monospace(format!("FRAME    {:7.2} ms\nCPU      {:7.2} ms\nGPU      {:>7} ms\n1%       {:>7} fps\n0.1%     {:>7} fps\nMESH     {:7.1} MiB\nRAM      {:>7} MiB",
            r.mean_ms,r.cpu_ms,ms(r.gpu_ms),ms(r.low_1),ms(r.low_01),self.stats.mesh_bytes as f32/1048576.,r.ram_mib.map_or("—".into(),|r|r.to_string())));
    }
    fn inspect_scene(&mut self, ui: &mut Ui) {
        if let Some(test) = &self.play {
            ui.label(
                RichText::new(format!("Матч   /   {:?}", test.sim.frame.status.phase))
                    .color(ORANGE),
            );
            ui.selectable_value(&mut self.follow, None, "Свободная камера");
            for p in &test.sim.frame.players {
                ui.selectable_value(
                    &mut self.follow,
                    Some(p.id as usize),
                    format!(
                        "{}   ·   {} HP   ·   {}/{}",
                        p.name, p.hp, p.kills, p.deaths
                    ),
                );
            }
            return;
        }
        let doc = &mut self.doc;
        let map = &mut doc.data.map;
        let mut change = false;
        let node = self.pick;
        let i = node.1;
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}  /  {:02}", label(node.0), i + 1)).color(ORANGE));
        });
        if let Some(pos) = node.edit(map) {
            ui.label("Положение, м");
            change |= xyz(ui, pos);
            match node.0 {
                Kind::Spawn => {
                    let v = &mut map.spawns[i];
                    ui.horizontal(|ui| {
                        change |= ui.selectable_value(&mut v.side, 0, "Sounder").changed();
                        change |= ui.selectable_value(&mut v.side, 1, "Cinder").changed();
                    });
                    change |= ui
                        .add(
                            Slider::new(&mut v.yaw, -std::f32::consts::PI..=std::f32::consts::PI)
                                .text("Азимут"),
                        )
                        .changed();
                }
                Kind::Light => {
                    let l = &mut map.lights[i];
                    let mut c = l.color.to_array();
                    if ui.color_edit_button_rgb(&mut c).changed() {
                        l.color = c.into();
                        change = true;
                    }
                    change |= ui
                        .add(Slider::new(&mut l.radius, 0.1..=30.).text("Радиус"))
                        .changed();
                    ui.label("Линейный RGB");
                    change |= xyz(ui, &mut l.color);
                }
                Kind::Solid => {
                    let b = &mut map.solids[i];
                    ui.label("Размер, м");
                    if xyz(ui, &mut b.size) {
                        b.size = b.size.max(Vec3::splat(0.01));
                        change = true;
                    }
                    ComboBox::from_label("Материал")
                        .selected_text(format!("{:?}", b.surface))
                        .show_ui(ui, |ui| {
                            for s in [
                                Surface::Stone,
                                Surface::Metal,
                                Surface::Wood,
                                Surface::Glass,
                            ] {
                                change |= ui
                                    .selectable_value(&mut b.surface, s, format!("{s:?}"))
                                    .changed();
                            }
                        });
                }
                Kind::Site => {
                    change |= ui
                        .add(Slider::new(&mut map.sites[i].radius, 0.5..=11.).text("Радиус"))
                        .changed()
                }
                Kind::Ladder => {
                    change |= ui
                        .add(Slider::new(&mut map.ladders[i].height, 0.5..=10.).text("Высота"))
                        .changed()
                }
                _ => {}
            }
            ui.horizontal(|ui| {
                if ui.button("Фокус  F").clicked() {
                    self.action = Some(Action::Focus)
                }
                if ui.button("Удалить").clicked() {
                    change |= node.delete(map);
                    self.pick = Node(node.0, i.saturating_sub(1));
                }
            });
        }
        ui.menu_button("+ Создать объект", |ui| {
            for kind in KINDS {
                if ui.button(label(kind)).clicked() {
                    let origin = self.camera.eye;
                    let dir = self.camera.look.forward();
                    let p = self
                        .level
                        .world
                        .ray(origin, dir, 95.)
                        .map_or(origin + dir * 4., |p| p.point + Vec3::Y * 0.015);
                    self.pick = kind.push(map, p);
                    change = true;
                    ui.close();
                }
            }
        });
        if change {
            doc.checkpoint(ui.input(|i| i.pointer.primary_down()));
        }
        ui.separator();
        ui.label(
            RichText::new(
                "Координаты в метрах. Вверх по Y. Меш окружения редактируется в Blender.",
            )
            .color(DIM),
        );
        if doc.conflict {
            ui.label(RichText::new("На диске есть правки. F5 для загрузки.").color(ORANGE));
        }
    }
    fn materials(&mut self, ui: &mut Ui) {
        let p = &self.preview;
        let e = &self.entries[p.index];
        ui.label(RichText::new(&e.file).color(ORANGE));
        ui.monospace(format!(
            "{} tris   ·   {} clips",
            e.triangles,
            e.clips.len()
        ));
        heading(ui, "PBR  /  МАТЕРИАЛ");
        if p.materials.is_empty() {
            return;
        }
        self.material = self.material.min(p.materials.len() - 1);
        ComboBox::from_id_salt("mat")
            .selected_text(&p.materials[self.material].name)
            .show_ui(ui, |ui| {
                for (i, r) in p.materials.iter().enumerate() {
                    ui.selectable_value(&mut self.material, i, &r.name);
                }
            });
        let area = &p.materials[self.material];
        let table = &mut self.doc.data.palette.0;
        let mut mat = table.get(&area.name).copied().unwrap_or(area.source);
        let mut changed = ui.color_edit_button_rgb(&mut mat.color).changed();
        changed |= ui
            .add(Slider::new(&mut mat.roughness, 0.0..=1.).text("Шероховатость"))
            .changed();
        changed |= ui
            .add(Slider::new(&mut mat.metallic, 0.0..=1.).text("Металл"))
            .changed();
        changed |= ui
            .add(Slider::new(&mut mat.emission, 0.0..=5.).text("Свечение"))
            .changed();
        changed |= ui
            .add(Slider::new(&mut mat.layer, 0..=6).text("Слой"))
            .changed();
        if changed {
            table.insert(area.name.clone(), mat);
        }
        if ui.button("Исходный материал").clicked() {
            table.remove(&area.name);
            changed = true;
        }
        if changed {
            self.doc.checkpoint(ui.input(|i| i.pointer.primary_down()));
            self.action = Some(Action::Refresh)
        }
        ui.label(RichText::new("Общий параметр всех частей с таким именем.").color(DIM));
    }
    fn animation(&mut self, ui: &mut Ui) {
        let p = &mut self.preview;
        let e = &self.entries[p.index];
        if e.clips.is_empty() {
            return;
        }
        heading(ui, "АНИМАЦИЯ");
        ComboBox::from_id_salt("actions")
            .selected_text(&e.clips[p.clip].0)
            .show_ui(ui, |ui| {
                for (i, (n, _)) in e.clips.iter().enumerate() {
                    if ui.selectable_value(&mut p.clip, i, n).changed() {
                        p.clock = 0.;
                        p.playing = true;
                    }
                }
            });
        ui.horizontal(|ui| {
            if ui
                .button(if p.playing {
                    "Пауза"
                } else {
                    "Играть"
                })
                .clicked()
            {
                p.playing = !p.playing;
            }
            if ui.button("В начало").clicked() {
                p.clock = 0.;
            }
        });
        if ui
            .add(Slider::new(&mut p.clock, 0.0..=e.clips[p.clip].1).suffix(" с"))
            .changed()
        {
            p.playing = false;
        }
    }
    fn weapon_ui(&mut self, ui: &mut Ui) {
        let s = &mut self.doc.data.weapons.0[self.weapon];
        let mut c = ui.text_edit_singleline(&mut s.name).changed();
        c |= ui
            .checkbox(&mut s.full_auto, "Автоматический огонь")
            .changed();
        c |= ui
            .add(Slider::new(&mut s.price, 0..=6000).text("Цена"))
            .changed();
        c |= ui
            .add(Slider::new(&mut s.damage, 0..=250).text("Урон"))
            .changed();
        c |= ui
            .add(Slider::new(&mut s.clip, 1..=125).text("Магазин"))
            .changed();
        c |= ui
            .add(Slider::new(&mut s.reserve, 0..=500).text("Запас"))
            .changed();
        c |= ui
            .add(Slider::new(&mut s.pellets, 1..=16).text("Дробин"))
            .changed();
        for (name, value, min, max) in [
            ("Интервал", &mut s.period, 0.025, 4.),
            ("Зарядка", &mut s.reload_time, 0.1, 10.),
            ("С пустым", &mut s.empty_time, 0.1, 10.),
            ("Скорость", &mut s.speed, 1.5, 9.),
            ("Разброс", &mut s.spread, 0., 0.1),
            ("На ходу", &mut s.move_spread, 0., 0.5),
            ("Дальность", &mut s.range, 0.1, 256.),
            ("Пробитие", &mut s.penetration, 0., 5.),
        ] {
            c |= ui.add(Slider::new(value, min..=max).text(name)).changed();
        }
        ui.collapsing("Отдача", |ui| {
            for (i, v) in s.pattern.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.monospace(format!("{:02}", i + 1));
                    c |= ui.add(DragValue::new(&mut v.x).speed(0.01)).changed();
                    c |= ui.add(DragValue::new(&mut v.y).speed(0.01)).changed();
                });
            }
        });
        if c {
            self.doc.checkpoint(ui.input(|i| i.pointer.primary_down()));
        }
    }
    fn hitboxes(&mut self, ui: &mut Ui) {
        let b = &mut self.doc.data.boxes;
        let mut changed = false;
        for (i, (name, sz)) in [
            ("Голова", &mut b.head),
            ("Корпус", &mut b.body),
            ("Ноги", &mut b.legs),
        ]
        .into_iter()
        .enumerate()
        {
            ui.label(RichText::new(name).color([ORANGE, MINT, PAPER][i]));
            changed |= xyz(ui, sz);
            changed |= ui
                .add(Slider::new(&mut b.height[i], 0.1..=2.2).text("Высота"))
                .changed();
            changed |= ui
                .add(Slider::new(&mut b.multipliers[i], 0.1..=10.).text("Урон ×"))
                .changed();
        }
        ui.label(
            RichText::new("Половинные размеры зоны в метрах. Показана стойка стоя.").color(DIM),
        );
        if changed {
            self.doc.checkpoint(ui.input(|i| i.pointer.primary_down()));
        }
    }
    fn particles(&mut self, ui: &mut Ui) {
        let f = &mut self.doc.data.effects;
        ui.label(RichText::new("Попадание в металл").color(ORANGE));
        let mut c = ui
            .add(Slider::new(&mut f.sparks, 0..=64).text("Искры"))
            .changed();
        c |= ui
            .add(Slider::new(&mut f.fragments, 0..=64).text("Осколки"))
            .changed();
        c |= ui
            .add(Slider::new(&mut f.gravity, 0.1..=26.).text("Гравитация"))
            .changed();
        c |= ui
            .add(Slider::new(&mut f.bounciness, 0.0..=0.95).text("Отскок"))
            .changed();
        c |= ui
            .add(Slider::new(&mut f.lifetime, 0.03..=3.).text("Время"))
            .changed();
        c |= ui
            .add(Slider::new(&mut f.speed, 0.1..=20.).text("Скорость"))
            .changed();
        c |= ui
            .add(Slider::new(&mut f.mark, 0.005..=0.3).text("Декаль"))
            .changed();
        if c {
            self.doc.checkpoint(ui.input(|i| i.pointer.primary_down()));
        }
        if ui.button("Воспроизвести").clicked() {
            self.action = Some(Action::Emit)
        }
    }
}
