//! egui-winit keeps its pointer in logical points. A stationary cursor does
//! not get a new CursorMoved when the UI zoom changes, including frame zero.
//! Reproject only into egui; raw view input must never see synthetic motion.
use winit::{
    dpi::PhysicalPosition,
    event::{DeviceId, WindowEvent},
    window::Window,
};

#[derive(Default)]
pub(super) struct Pointer {
    physical: Option<(DeviceId, PhysicalPosition<f64>)>,
    density: f32,
}

impl Pointer {
    pub fn on_scale(&mut self, density: f32) -> Option<WindowEvent> {
        if self.density == density {
            return None;
        }
        self.density = density;
        self.motion()
    }

    fn motion(&self) -> Option<WindowEvent> {
        let (device_id, position) = self.physical?;
        Some(WindowEvent::CursorMoved {
            device_id,
            position,
        })
    }

    pub fn before(&mut self, window: &Window, event: &WindowEvent) -> Option<WindowEvent> {
        self.observe(event, || client_position(window))
    }

    fn observe(
        &mut self,
        event: &WindowEvent,
        fallback: impl FnOnce() -> Option<PhysicalPosition<f64>>,
    ) -> Option<WindowEvent> {
        match *event {
            WindowEvent::CursorMoved {
                device_id,
                position,
            } => {
                self.physical = Some((device_id, position));
            }
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => {
                self.physical = None;
            }
            // A new monitor DPI can be offset by the next zoom adjustment.
            // Even if the final density is unchanged, a move between these
            // events may have been converted with the interim DPI.
            WindowEvent::ScaleFactorChanged { .. } => self.density = 0.,
            WindowEvent::MouseInput {
                device_id,
                state: winit::event::ElementState::Pressed,
                ..
            } if self.physical.is_none() => {
                // A window can appear under a motionless pointer. Win32 can
                // deliver the button before winit delivers any position.
                self.physical = Some((device_id, fallback()?));
                return self.motion();
            }
            _ => {}
        }
        None
    }
}

#[cfg(not(windows))]
fn client_position(_: &Window) -> Option<PhysicalPosition<f64>> {
    None
}

#[cfg(windows)]
fn client_position(window: &Window) -> Option<PhysicalPosition<f64>> {
    use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};
    let mut screen = POINT { x: 0, y: 0 };
    // SAFETY: screen is a writable POINT for the entire call.
    if unsafe { GetCursorPos(&mut screen) } == 0 {
        return None;
    }
    let origin = window.inner_position().ok()?;
    let size = window.inner_size();
    let x = f64::from(screen.x) - f64::from(origin.x);
    let y = f64::from(screen.y) - f64::from(origin.y);
    ((0.0..f64::from(size.width)).contains(&x) && (0.0..f64::from(size.height)).contains(&y))
        .then_some(PhysicalPosition::new(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_changes_only_reproject_valid_physical_positions_once() {
        let mut pointer = Pointer::default();
        let position = PhysicalPosition::new(220., 568.);
        assert!(pointer.on_scale(1.).is_none());
        let device_id = DeviceId::dummy();
        let motion = WindowEvent::CursorMoved {
            device_id,
            position,
        };
        assert!(pointer.observe(&motion, || unreachable!()).is_none());
        for density in [720. / 645., 0.7, 1.55, 1.] {
            let Some(WindowEvent::CursorMoved {
                position: current, ..
            }) = pointer.on_scale(density)
            else {
                panic!("Expected cursor refresh on zoom change")
            };
            assert_eq!(current, position);
            assert!(pointer.on_scale(density).is_none());
        }
        let leave = WindowEvent::CursorLeft { device_id };
        assert!(pointer.observe(&leave, || unreachable!()).is_none());
        assert!(pointer.on_scale(0.5).is_none());
    }

    #[test]
    fn first_press_queries_a_missing_position_only_once_and_focus_clears_it() {
        use winit::event::{ElementState, MouseButton};
        let mut pointer = Pointer::default();
        let press = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Left,
        };
        assert!(pointer.observe(&press, || None).is_none());
        let point = PhysicalPosition::new(130., 66.);
        assert!(matches!(
            pointer.observe(&press, || Some(point)),
            Some(WindowEvent::CursorMoved {position, ..}) if position == point
        ));
        assert!(pointer.observe(&press, || unreachable!()).is_none());
        assert!(
            pointer
                .observe(&WindowEvent::Focused(false), || unreachable!())
                .is_none()
        );
        assert!(pointer.on_scale(1.25).is_none());
    }
}
