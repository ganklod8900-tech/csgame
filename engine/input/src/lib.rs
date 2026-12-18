//! Raw viewport input. Press edges are consumed once, held state persists across ticks.
use glam::Vec2;
use std::collections::HashSet;
use tide_core::Look;
pub use winit::keyboard::KeyCode as Key;
use winit::{
    event::{DeviceEvent, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::PhysicalKey,
    window::{CursorGrabMode, Window},
};
#[derive(Default)]
pub struct Input {
    held: HashSet<Key>,
    pressed: HashSet<Key>,
    pub captured: bool,
    // Windows may emit a relative move for the cursor confinement itself.
    // Arm once the viewport has consumed its first input frame.
    armed: bool,
    pub motion: Vec2,
    pub fire: bool,
    pub shot: bool,
    pub aim: bool,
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
    pub fn event(&mut self, e: &WindowEvent) {
        match e {
            WindowEvent::Focused(true) if self.captured => {
                self.armed = false;
                self.motion = Vec2::ZERO;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(k) = event.physical_key {
                    if event.state.is_pressed() {
                        if self.held.insert(k) {
                            self.pressed.insert(k);
                        }
                    } else {
                        self.held.remove(&k);
                    }
                }
            }
            WindowEvent::MouseInput { button, state, .. } => {
                let down = *state == ElementState::Pressed;
                match button {
                    MouseButton::Left => {
                        self.fire = down;
                        self.shot |= down
                    }
                    MouseButton::Right => self.aim = down,
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                self.wheel += dy.signum() as i32
            }
            _ => (),
        }
    }
    pub fn adjust(&mut self, look: &mut Look, sensitivity: f32) {
        self.armed = self.captured;
        let v = std::mem::take(&mut self.motion) * sensitivity * 0.001;
        look.yaw += v.x;
        look.pitch -= v.y;
        look.clamp()
    }
    pub fn down(&self, k: Key) -> bool {
        self.held.contains(&k)
    }
    pub fn take(&mut self, k: Key) -> bool {
        self.pressed.remove(&k)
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
        self.shot = false;
        self.wheel = 0;
    }
    pub fn fired(&mut self) -> bool {
        std::mem::take(&mut self.shot) || self.fire
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
