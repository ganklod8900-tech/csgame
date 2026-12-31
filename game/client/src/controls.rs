//! Local action bindings. Only normalized game commands cross the wire.
//! The editor, menus, team radio and replay timeline keep their own shortcuts.
use egui::{Grid, Ui, vec2};
use serde::{Deserialize, Serialize};
use tide_input::{Button, Input, Key, MouseButton as Mouse};
use tide_ui::{MINT, ORANGE};
use winit::event::WindowEvent;

macro_rules! bindings {
    ($($code:ident => $button:expr, $label:literal;)*) => {
        #[derive(Copy, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
        enum Code { $($code),* }

        impl Code {
            const ALL: &[Self] = &[$(Self::$code),*];

            fn button(self) -> Button {
                match self { $(Self::$code => $button),* }
            }
            fn name(self) -> &'static str {
                match self { $(Self::$code => $label),* }
            }
            fn lookup(button: Button) -> Option<Self> {
                Self::ALL.iter().copied().find(|code| code.button() == button)
            }
        }
    }
}

// Only physical positions that can be bound in gameplay. In particular, a
// swap must never cause a new button to activate the microphone.
bindings! {
    A => Button::Key(Key::KeyA), "A";
    C => Button::Key(Key::KeyC), "C";
    D => Button::Key(Key::KeyD), "D";
    E => Button::Key(Key::KeyE), "E";
    F => Button::Key(Key::KeyF), "F";
    G => Button::Key(Key::KeyG), "G";
    H => Button::Key(Key::KeyH), "H";
    I => Button::Key(Key::KeyI), "I";
    J => Button::Key(Key::KeyJ), "J";
    L => Button::Key(Key::KeyL), "L";
    M => Button::Key(Key::KeyM), "M";
    N => Button::Key(Key::KeyN), "N";
    O => Button::Key(Key::KeyO), "O";
    P => Button::Key(Key::KeyP), "P";
    Q => Button::Key(Key::KeyQ), "Q";
    R => Button::Key(Key::KeyR), "R";
    S => Button::Key(Key::KeyS), "S";
    T => Button::Key(Key::KeyT), "T";
    U => Button::Key(Key::KeyU), "U";
    V => Button::Key(Key::KeyV), "V";
    W => Button::Key(Key::KeyW), "W";
    X => Button::Key(Key::KeyX), "X";
    Y => Button::Key(Key::KeyY), "Y";
    Z => Button::Key(Key::KeyZ), "Z";
    Digit1 => Button::Key(Key::Digit1), "1";
    Digit2 => Button::Key(Key::Digit2), "2";
    Digit3 => Button::Key(Key::Digit3), "3";
    Digit4 => Button::Key(Key::Digit4), "4";
    Digit5 => Button::Key(Key::Digit5), "5";
    Digit6 => Button::Key(Key::Digit6), "6";
    Digit7 => Button::Key(Key::Digit7), "7";
    Digit8 => Button::Key(Key::Digit8), "8";
    Digit9 => Button::Key(Key::Digit9), "9";
    Digit0 => Button::Key(Key::Digit0), "0";
    ShiftL => Button::Key(Key::ShiftLeft), "Shift L";
    ShiftR => Button::Key(Key::ShiftRight), "Shift R";
    CtrlL => Button::Key(Key::ControlLeft), "Ctrl L";
    CtrlR => Button::Key(Key::ControlRight), "Ctrl R";
    Space => Button::Key(Key::Space), "Пробел";
    Up => Button::Key(Key::ArrowUp), "Вверх";
    Left => Button::Key(Key::ArrowLeft), "Влево";
    Down => Button::Key(Key::ArrowDown), "Вниз";
    Right => Button::Key(Key::ArrowRight), "Вправо";
    Minus => Button::Key(Key::Minus), "−";
    Equal => Button::Key(Key::Equal), "=";
    Comma => Button::Key(Key::Comma), ",";
    Period => Button::Key(Key::Period), ".";
    Lmb => Button::Mouse(Mouse::Left), "ЛКМ";
    Rmb => Button::Mouse(Mouse::Right), "ПКМ";
    Middle => Button::Mouse(Mouse::Middle), "Мышь 3";
    Back => Button::Mouse(Mouse::Back), "Мышь 4";
    Forward => Button::Mouse(Mouse::Forward), "Мышь 5";
}

type Pair = [Option<Code>; 2];

macro_rules! actions {
    ($($action:ident, $field:ident, $label:literal, $primary:ident, $other:expr;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Action { $($action),* }

        impl Action {
            const ALL: &[Self] = &[$(Self::$action),*];

            fn name(self) -> &'static str {
                match self { $(Self::$action => $label),* }
            }
        }

        // Named entries allow adding actions without reordering saved profiles.
        #[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
        #[serde(default)]
        struct Map { $($field: Pair),* }

        impl Default for Map {
            fn default() -> Self {
                Self { $($field: [Some(Code::$primary), $other]),* }
            }
        }
        impl Map {
            fn pair(&self, a: Action) -> Pair {
                match a { $(Action::$action => self.$field),* }
            }
            fn slot(&mut self, target: Target) -> &mut Option<Code> {
                match target.0 { $(Action::$action => &mut self.$field[target.1]),* }
            }
        }
    }
}

actions! {
    Forward, forward, "Вперёд", W, None;
    Back, back, "Назад", S, None;
    Left, left, "Влево", A, None;
    Right, right, "Вправо", D, None;
    Jump, jump, "Прыжок", Space, None;
    Crouch, crouch, "Присесть", CtrlL, Some(Code::C);
    Walk, walk, "Тихий шаг", ShiftL, None;
    Fire, fire, "Огонь", Lmb, None;
    Aim, aim, "Прицелиться", Rmb, None;
    Reload, reload, "Перезарядить", R, None;
    Use, interact, "Устройство", E, None;
    Inspect, inspect, "Осмотреть", F, None;
    Primary, primary, "Основное", Digit1, None;
    Pistol, pistol, "Пистолет", Digit2, None;
    Knife, knife, "Нож", Digit3, None;
    Grenade, grenade, "Граната", Digit4, None;
    Rally, rally, "Метка сбора", Middle, Some(Code::Z);
    Danger, danger, "Опасность", X, None;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Target(Action, usize);

impl Map {
    fn find(&self, code: Code) -> Option<Target> {
        for &action in Action::ALL {
            if let Some(i) = self.pair(action).iter().position(|c| *c == Some(code)) {
                return Some(Target(action, i));
            }
        }
        None
    }
    fn valid(&self) -> bool {
        Action::ALL.iter().copied().all(|action| {
            let pair = self.pair(action);
            pair[0].is_some()
                && pair.into_iter().enumerate().all(|(i, key)| {
                    key.is_none_or(|code| self.find(code) == Some(Target(action, i)))
                })
        })
    }
    fn assign(&mut self, to: Target, key: Option<Code>) -> Result<(), &'static str> {
        let mut next = self.clone();
        let old = self.pair(to.0)[to.1];
        if let Some(source) = key.and_then(|code| self.find(code)) {
            *next.slot(source) = old;
        }
        *next.slot(to) = key;
        for &action in Action::ALL {
            let [first, second] = next.pair(action);
            if first.is_none() {
                if second.is_none() {
                    return Err("Действию нужна хотя бы одна кнопка.");
                }
                *next.slot(Target(action, 0)) = second;
                *next.slot(Target(action, 1)) = None;
            }
        }
        if !next.valid() {
            return Err("Эта кнопка уже занята.");
        }
        *self = next;
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Controls {
    map: Map,
    wheel_off: bool,
    reverse_wheel: bool,
    #[serde(skip)]
    waiting: Option<Target>,
    #[serde(skip)]
    warning: Option<&'static str>,
}
impl Controls {
    pub fn validate(&mut self) {
        // Alpha 4 profiles did not have callouts. A player may already have
        // bound all three new defaults. Never reset their movement/fire map.
        for action in [Action::Rally, Action::Danger] {
            let pair = self.map.pair(action);
            if pair == Map::default().pair(action) {
                let mut free = pair
                    .into_iter()
                    .flatten()
                    .filter(|&code| self.map.find(code).is_some_and(|target| target.0 == action));
                let first = free.next().or_else(|| {
                    [Code::V, Code::G, Code::H, Code::Q]
                        .into_iter()
                        .chain(Code::ALL.iter().copied())
                        .find(|&k| self.map.find(k).is_none())
                });
                let second = free.next();
                *self.map.slot(Target(action, 0)) = first;
                *self.map.slot(Target(action, 1)) = second;
            }
        }
        if !self.map.valid() {
            self.map = Map::default();
            tracing::warn!("Restored controls after conflicting or missing bindings");
        }
    }
    pub fn cancel(&mut self) {
        self.waiting = None;
        self.warning = None;
    }
    pub fn label(&self, a: Action) -> &'static str {
        self.map.pair(a)[0].map_or("—", Code::name)
    }
    pub fn down(&self, input: &Input, a: Action) -> bool {
        self.map
            .pair(a)
            .into_iter()
            .flatten()
            .any(|k| input.down(k.button()))
    }
    pub fn take(&self, input: &mut Input, a: Action) -> bool {
        // Drain both edges even if the first one was pressed.
        let mut pressed = false;
        for code in self.map.pair(a).into_iter().flatten() {
            pressed |= input.take(code.button());
        }
        pressed
    }
    pub fn active(&self, input: &mut Input, a: Action) -> bool {
        self.take(input, a) || self.down(input, a)
    }
    pub fn axis(&self, input: &Input) -> glam::Vec2 {
        let key = |a| i8::from(self.down(input, a));
        glam::Vec2::new(
            f32::from(key(Action::Right) - key(Action::Left)),
            f32::from(key(Action::Forward) - key(Action::Back)),
        )
    }
    pub fn wheel(&self, input: &mut Input) -> i32 {
        let turn = std::mem::take(&mut input.wheel).signum();
        if self.wheel_off {
            0
        } else if self.reverse_wheel {
            -turn
        } else {
            turn
        }
    }
    fn bind(&mut self, button: Button) {
        let Some(target) = self.waiting else { return };
        let code = match button {
            Button::Key(Key::Escape) => {
                self.cancel();
                return;
            }
            Button::Key(Key::Backspace) => None,
            _ => match Code::lookup(button) {
                Some(code) => Some(code),
                None => {
                    self.warning =
                        Some("Эта кнопка зарезервирована. Выберите другую или нажмите Esc.");
                    return;
                }
            },
        };
        self.warning = self.map.assign(target, code).err();
        if self.warning.is_none() {
            self.waiting = None;
        }
    }
    pub fn intercept(&mut self, event: &WindowEvent) -> bool {
        if self.waiting.is_none() {
            return false;
        }
        if let WindowEvent::Focused(false) = event {
            self.cancel();
        }
        if let Some((button, true)) = Button::change(event) {
            self.bind(button);
            return true;
        }
        false
    }
    pub fn panel(&mut self, ui: &mut Ui) {
        if let Some(Target(action, _)) = self.waiting {
            ui.colored_label(
                MINT,
                format!("{}  /  Нажмите кнопку. Esc отменяет выбор.", action.name()),
            );
        } else {
            ui.weak("Выберите ячейку. Занятые кнопки поменяются местами.");
        }
        if let Some(text) = self.warning {
            ui.colored_label(ORANGE, text);
        }
        Grid::new("gameplay_key_map")
            .num_columns(3)
            .spacing(vec2(12., 5.))
            .show(ui, |ui| {
                ui.strong("Действие");
                ui.label("Основная");
                ui.label("Вторая");
                ui.end_row();
                for &action in Action::ALL {
                    ui.label(action.name());
                    for (index, k) in self.map.pair(action).into_iter().enumerate() {
                        let target = Target(action, index);
                        let active = self.waiting == Some(target);
                        let title = if active {
                            "…"
                        } else {
                            k.map_or("—", Code::name)
                        };
                        let button = egui::Button::new(title).selected(active);
                        if ui.add_sized([110., 24.], button).clicked() {
                            self.waiting = Some(target);
                            self.warning = None;
                        }
                    }
                    ui.end_row();
                }
            });
        ui.separator();
        let mut enabled = !self.wheel_off;
        ui.checkbox(&mut enabled, "Смена оружия колёсиком");
        self.wheel_off = !enabled;
        ui.add_enabled_ui(enabled, |ui| {
            ui.checkbox(&mut self.reverse_wheel, "Обратное направление");
        });
        ui.weak("Backspace снимает лишнее назначение. B, K, Tab, Enter, Esc и служебные клавиши закреплены.");
        if ui.button("Вернуть управление по умолчанию").clicked() {
            *self = Self::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn press(c: &mut Controls, a: Action, slot: usize, code: Code) {
        c.waiting = Some(Target(a, slot));
        c.bind(code.button());
    }
    #[test]
    fn defaults_are_unique_and_reserved_buttons_never_bind() {
        let mut c = Controls::default();
        assert!(c.map.valid());
        for &key in Code::ALL {
            assert_eq!(Code::lookup(key.button()), Some(key));
        }
        for key in [Key::KeyK, Key::KeyB, Key::Tab, Key::F1, Key::F2, Key::Enter] {
            c.waiting = Some(Target(Action::Fire, 0));
            c.bind(Button::Key(key));
            assert_eq!(c.map, Map::default());
            assert!(c.warning.is_some());
            c.bind(Button::Key(Key::Escape));
            assert!(c.waiting.is_none() && c.warning.is_none());
        }
    }
    #[test]
    fn no_assignable_button_can_remove_the_last_key_of_another_action() {
        let original = Map::default();
        for &action in Action::ALL {
            for slot in 0..2 {
                for &code in Code::ALL {
                    let mut map = original.clone();
                    if map.assign(Target(action, slot), Some(code)).is_err() {
                        assert_eq!(map, original);
                    }
                    assert!(map.valid());
                }
            }
        }
    }
    #[test]
    fn older_custom_profiles_keep_all_keys_when_callout_defaults_are_taken() {
        let mut c: Controls = serde_json::from_str(
            r#"{"map":{"jump":["Middle","Z"],"reload":["X",null],"back":["Down",null]}}"#,
        )
        .unwrap();
        c.validate();
        assert!(c.map.valid());
        assert_eq!(c.map.jump, [Some(Code::Middle), Some(Code::Z)]);
        assert_eq!(c.map.reload, [Some(Code::X), None]);
        assert_eq!(c.map.back, [Some(Code::Down), None]);
        let saved = c.map.clone();
        c.validate();
        assert_eq!(c.map, saved);
    }
    #[test]
    fn exchange_primary_and_promote_alternative() {
        let mut c = Controls::default();
        press(&mut c, Action::Use, 0, Code::F);
        assert_eq!(c.map.interact, [Some(Code::F), None]);
        assert_eq!(c.map.inspect, [Some(Code::E), None]);
        let before = c.map.clone();
        press(&mut c, Action::Jump, 1, Code::F);
        assert_eq!(c.map, before);
        assert!(c.warning.is_some());
        press(&mut c, Action::Jump, 1, Code::Back);
        c.waiting = Some(Target(Action::Jump, 0));
        c.bind(Button::Key(Key::Backspace));
        assert_eq!(c.map.jump, [Some(Code::Back), None]);
        assert!(c.map.valid());
    }
    #[test]
    fn recording_a_side_button_consumes_only_its_press_and_focus_loss_cancels() {
        use winit::event::{DeviceId, ElementState};
        let mut controls = Controls::default();
        let button = |state| WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state,
            button: Mouse::Forward,
        };
        controls.waiting = Some(Target(Action::Use, 0));
        assert!(!controls.intercept(&button(ElementState::Released)));
        assert!(controls.intercept(&button(ElementState::Pressed)));
        assert_eq!(controls.label(Action::Use), "Мышь 5");
        assert!(!controls.intercept(&button(ElementState::Released)));
        controls.waiting = Some(Target(Action::Fire, 0));
        assert!(!controls.intercept(&WindowEvent::Focused(false)));
        assert!(!controls.intercept(&button(ElementState::Pressed)));
        assert_eq!(controls.label(Action::Fire), "ЛКМ");
        assert_eq!(controls.label(Action::Use), "Мышь 5");
    }
    #[test]
    fn two_taps_in_one_tick_emit_one_action_then_a_fresh_press() {
        let mut c = Controls::default();
        let mut input = Input::default();
        press(&mut c, Action::Fire, 1, Code::Forward);
        for k in [Code::Lmb, Code::Forward] {
            input.change(k.button(), true);
            input.change(k.button(), false);
        }
        assert!(c.active(&mut input, Action::Fire));
        assert!(!c.active(&mut input, Action::Fire));
        input.change(Code::Forward.button(), true);
        assert!(c.active(&mut input, Action::Fire));
        assert!(c.active(&mut input, Action::Fire));
        input.change(Code::Forward.button(), false);
        assert!(!c.active(&mut input, Action::Fire));
    }
    #[test]
    fn bindings_and_wheel_persist_but_pending_capture_never_does() {
        let mut c = Controls::default();
        press(&mut c, Action::Left, 1, Code::Left);
        press(&mut c, Action::Forward, 1, Code::Up);
        c.reverse_wheel = true;
        c.waiting = Some(Target(Action::Jump, 1));
        let bytes = serde_json::to_vec(&c).unwrap();
        let mut stored: Controls = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(stored.map, c.map);
        assert!(stored.waiting.is_none());
        let mut input = Input::default();
        input.change(Code::Up.button(), true);
        input.change(Code::Left.button(), true);
        assert_eq!(stored.axis(&input), glam::Vec2::new(-1., 1.));
        input.wheel = 3;
        assert_eq!(stored.wheel(&mut input), -1);
        assert_eq!(stored.wheel(&mut input), 0);
        stored.wheel_off = true;
        input.wheel = 1;
        assert_eq!(stored.wheel(&mut input), 0);
        assert_eq!(input.wheel, 0);
        stored.map.jump = stored.map.fire;
        stored.validate();
        assert_eq!(stored.map, Map::default());
    }
}
