//! Raw viewport input. Press edges are consumed once, held state persists across ticks.
use glam::Vec2;
use std::collections::HashSet;
use tide_core::Look;
pub use winit::event::MouseButton;
pub use winit::keyboard::KeyCode as Key;
use winit::{
    event::{DeviceEvent, MouseScrollDelta, WindowEvent},
    keyboard::PhysicalKey,
    window::{CursorGrabMode, Window},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    Key(Key),
    Mouse(MouseButton),
}

impl From<Key> for Button {
    fn from(key: Key) -> Self {
        Self::Key(key)
    }
}

impl Button {
    /// Ignore OS key repeat and synthetic presses after a focus change.
    /// A synthetic release may still need to clear a held button.
    pub fn change(event: &WindowEvent) -> Option<(Self, bool)> {
        match event {
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } if !event.repeat => {
                let PhysicalKey::Code(key) = event.physical_key else {
                    return None;
                };
                let pressed = event.state.is_pressed();
                (!pressed || !*is_synthetic).then_some((Self::Key(key), pressed))
            }
            WindowEvent::MouseInput { button, state, .. } => {
                Some((Self::Mouse(*button), state.is_pressed()))
            }
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct Input {
    held: HashSet<Button>,
    pressed: HashSet<Button>,
    pub captured: bool,
    // Windows may emit a relative move for the cursor confinement itself.
    // Arm once the viewport has consumed its first input frame.
    armed: bool,
    pub motion: Vec2,
    pub wheel: i32,
}
impl Input {
    pub fn capture(&mut self, window: &Window, capture: bool) {
        if capture {
            let _ = window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
        } else {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
        }
        window.set_cursor_visible(!capture);
        *self = Self {
            captured: capture,
            ..Default::default()
        };
    }
    pub fn device(&mut self, e: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (x, y) } = e
            && self.captured
            && self.armed
            && x.is_finite()
            && y.is_finite()
        {
            self.motion += Vec2::new(x as f32, y as f32)
        }
    }
    pub fn change(&mut self, button: Button, pressed: bool) {
        if pressed {
            if self.held.insert(button) {
                self.pressed.insert(button);
            }
        } else {
            self.held.remove(&button);
        }
    }
    pub fn event(&mut self, e: &WindowEvent) {
        if let Some((button, down)) = Button::change(e) {
            self.change(button, down);
        }
        match e {
            WindowEvent::Focused(false) => {
                self.held.clear();
                self.end_frame();
                self.motion = Vec2::ZERO;
                self.armed = false;
            }
            WindowEvent::Focused(true) if self.captured => {
                self.armed = false;
                self.motion = Vec2::ZERO;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                // A horizontal wheel event has dy = 0, whose signum is 1.
                if dy.is_finite() && dy != 0. {
                    self.wheel = self.wheel.saturating_add(dy.signum() as i32);
                }
            }
            _ => {}
        }
    }
    pub fn adjust(&mut self, look: &mut Look, sensitivity: f32) {
        self.armed = self.captured;
        let v = std::mem::take(&mut self.motion) * sensitivity * 0.001;
        look.yaw += v.x;
        look.pitch -= v.y;
        look.clamp()
    }
    pub fn down(&self, k: impl Into<Button>) -> bool {
        self.held.contains(&k.into())
    }
    pub fn take(&mut self, k: impl Into<Button>) -> bool {
        self.pressed.remove(&k.into())
    }
    pub fn axis(&self) -> Vec2 {
        let key = |k| self.down(k) as i32;
        Vec2::new(
            (key(Key::KeyD) - key(Key::KeyA)) as f32,
            (key(Key::KeyW) - key(Key::KeyS)) as f32,
        )
    }
    /// Discard unhandled edges in a UI frame. A fixed-step controller can
    /// delay this until it has consumed the pending shot.
    pub fn end_frame(&mut self) {
        self.pressed.clear();
        self.wheel = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presses_survive_release_until_consumed_and_repeats_are_ignored() {
        for button in [
            Button::Key(Key::KeyE),
            Button::Mouse(MouseButton::Back),
            Button::Mouse(MouseButton::Left),
        ] {
            let mut input = Input::default();
            input.change(button, true);
            assert!(input.down(button) && input.take(button));
            input.change(button, true);
            assert!(!input.take(button));
            input.change(button, false);
            input.change(button, true);
            input.change(button, false);
            assert!(!input.down(button));
            assert!(input.take(button) && !input.take(button));
            input.change(button, true);
            input.end_frame();
            assert!(!input.take(button) && input.down(button));
            input.change(Button::Key(Key::Space), true);
            input.wheel = 1;
            input.event(&WindowEvent::Focused(false));
            assert!(!input.down(button) && !input.take(Key::Space));
            assert_eq!(input.wheel, 0);
        }
    }
    #[test]
    fn confinement_does_not_rotate_camera() {
        let mut input = Input {
            captured: true,
            ..Default::default()
        };
        let mut look = Look::default();
        input.device(DeviceEvent::MouseMotion {
            delta: (711., 388.),
        });
        input.adjust(&mut look, 1.);
        assert_eq!(look.yaw, 0.);
        input.device(DeviceEvent::MouseMotion { delta: (3., -5.) });
        input.adjust(&mut look, 1.);
        assert!((look.yaw - 0.003).abs() < 0.000001 && (look.pitch - 0.005).abs() < 0.000001);
        input.event(&WindowEvent::Focused(true));
        input.device(DeviceEvent::MouseMotion {
            delta: (620., 345.),
        });
        assert_eq!(input.motion, Vec2::ZERO);
    }
}
