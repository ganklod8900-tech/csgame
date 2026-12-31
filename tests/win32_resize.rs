//! Test-only helper for pointer_window.py. XResizeWindow can crop Wine's
//! X11 surface without resizing the actual Win32 client area.
#[cfg(windows)]
fn main() {
    #[derive(Default)]
    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowA(class: *const i8, name: *const i8) -> isize;
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
        fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
        fn SetWindowPos(
            hwnd: isize,
            after: isize,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            flags: u32,
        ) -> i32;
    }
    // SAFETY: the window belongs to the test display. The title is a static
    // NUL-terminated string and the output structs live through both queries.
    unsafe {
        let hwnd = FindWindowA(std::ptr::null(), c"BREAKWATER   /   Tide Engine".as_ptr());
        assert_ne!(hwnd, 0);
        let mut outer = Rect::default();
        let mut inner = Rect::default();
        assert_ne!(GetWindowRect(hwnd, &mut outer), 0);
        assert_ne!(GetClientRect(hwnd, &mut inner), 0);
        assert_eq!((inner.right, inner.bottom), (1280, 720));
        const KEEP_POSITION_ORDER_FOCUS: u32 = 0x0002 | 0x0004 | 0x0010;
        let width = outer.right - outer.left - inner.right + 1024;
        let height = outer.bottom - outer.top - inner.bottom + 576;
        assert_ne!(
            SetWindowPos(hwnd, 0, 0, 0, width, height, KEEP_POSITION_ORDER_FOCUS),
            0
        );
    }
}
#[cfg(not(windows))]
fn main() {
    panic!("Compile this test helper for Windows");
}
