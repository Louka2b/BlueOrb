//! Native macOS `GameController.framework` (`GCController`) bridge.
//!
//! Modern macOS DriverKit drivers (Xbox Elite Series 2, Xbox Series X|S, DualSense,
//! DualShock 4, Switch Pro, Joy-Con, MFi) expose full button and analog state through
//! `GCController.extendedGamepad` even when `gilrs` / raw `IOHIDManager` lacks a UUID
//! mapping or misses button events.

#![allow(dead_code)]

#[cfg(target_os = "macos")]
use gilrs::Button;

use crate::pro_controller::Report;

#[derive(Debug, Clone)]
pub struct GcDeviceReport {
    pub id: String,
    pub name: String,
    pub category: String,
    pub report: Report,
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::{CStr, c_char, c_void};
    #[cfg(target_os = "macos")]
use gilrs::Button;
    use crate::pro_controller::Report;
    use super::GcDeviceReport;

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
        #[cfg(target_arch = "x86_64")]
        fn objc_msgSend_fpret();
    }

    #[link(name = "GameController", kind = "framework")]
    unsafe extern "C" {}

    #[inline]
    unsafe fn sel(name: &CStr) -> *mut c_void {
        unsafe { sel_registerName(name.as_ptr()) }
    }

    #[inline]
    unsafe fn msg_ptr(obj: *mut c_void, selector: *mut c_void) -> *mut c_void {
        if obj.is_null() {
            return std::ptr::null_mut();
        }
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, selector) }
    }

    #[inline]
    unsafe fn msg_usize(obj: *mut c_void, selector: *mut c_void) -> usize {
        if obj.is_null() {
            return 0;
        }
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, selector) }
    }

    #[inline]
    unsafe fn msg_ptr_at(obj: *mut c_void, selector: *mut c_void, index: usize) -> *mut c_void {
        if obj.is_null() {
            return std::ptr::null_mut();
        }
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, selector, index) }
    }

    #[inline]
    unsafe fn msg_set_bool(obj: *mut c_void, selector: *mut c_void, val: i8) {
        if obj.is_null() {
            return;
        }
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, selector, val) }
    }

    #[inline]
    unsafe fn msg_bool(obj: *mut c_void, selector: *mut c_void) -> bool {
        if obj.is_null() {
            return false;
        }
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i8 =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, selector) != 0 }
    }

    #[inline]
    unsafe fn msg_f32(obj: *mut c_void, selector: *mut c_void) -> f32 {
        if obj.is_null() {
            return 0.0;
        }
        #[cfg(target_arch = "x86_64")]
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> f32 =
            unsafe { std::mem::transmute(objc_msgSend_fpret as *const ()) };
        #[cfg(not(target_arch = "x86_64"))]
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> f32 =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, selector) }
    }

    unsafe fn nsstring_to_rust(ns: *mut c_void) -> String {
        if ns.is_null() {
            return String::new();
        }
        let utf8_sel = unsafe { sel(c"UTF8String") };
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *const c_char =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        let ptr = unsafe { f(ns, utf8_sel) };
        if ptr.is_null() {
            return String::new();
        }
        unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
    }

    pub struct MacGameControllers {
        cls_gc: *mut c_void,
        s_controllers: *mut c_void,
        s_count: *mut c_void,
        s_object_at: *mut c_void,
        s_vendor: *mut c_void,
        s_category: *mut c_void,
        s_extended: *mut c_void,
        s_is_pressed: *mut c_void,
        s_value: *mut c_void,
        s_btn_a: *mut c_void,
        s_btn_b: *mut c_void,
        s_btn_x: *mut c_void,
        s_btn_y: *mut c_void,
        s_l1: *mut c_void,
        s_r1: *mut c_void,
        s_l2: *mut c_void,
        s_r2: *mut c_void,
        s_menu: *mut c_void,
        s_options: *mut c_void,
        s_home: *mut c_void,
        s_l3: *mut c_void,
        s_r3: *mut c_void,
        s_dpad: *mut c_void,
        s_up: *mut c_void,
        s_down: *mut c_void,
        s_left: *mut c_void,
        s_right: *mut c_void,
        s_lstick: *mut c_void,
        s_rstick: *mut c_void,
        s_xaxis: *mut c_void,
        s_yaxis: *mut c_void,
    }

    // Accessed only on the App main thread alongside winit/gilrs
    unsafe impl Send for MacGameControllers {}

    impl MacGameControllers {
        pub fn new() -> Self {
            unsafe {
                let cls_gc = objc_getClass(c"GCController".as_ptr());
                if !cls_gc.is_null() {
                    let s_bg = sel(c"setShouldMonitorBackgroundEvents:");
                    let s_responds = sel(c"respondsToSelector:");
                    let f: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i8 =
                        std::mem::transmute(objc_msgSend as *const ());
                    if f(cls_gc, s_responds, s_bg) != 0 {
                        msg_set_bool(cls_gc, s_bg, 1);
                    }
                }
                Self {
                    cls_gc,
                    s_controllers: sel(c"controllers"),
                    s_count: sel(c"count"),
                    s_object_at: sel(c"objectAtIndex:"),
                    s_vendor: sel(c"vendorName"),
                    s_category: sel(c"productCategory"),
                    s_extended: sel(c"extendedGamepad"),
                    s_is_pressed: sel(c"isPressed"),
                    s_value: sel(c"value"),
                    s_btn_a: sel(c"buttonA"),
                    s_btn_b: sel(c"buttonB"),
                    s_btn_x: sel(c"buttonX"),
                    s_btn_y: sel(c"buttonY"),
                    s_l1: sel(c"leftShoulder"),
                    s_r1: sel(c"rightShoulder"),
                    s_l2: sel(c"leftTrigger"),
                    s_r2: sel(c"rightTrigger"),
                    s_menu: sel(c"buttonMenu"),
                    s_options: sel(c"buttonOptions"),
                    s_home: sel(c"buttonHome"),
                    s_l3: sel(c"leftThumbstickButton"),
                    s_r3: sel(c"rightThumbstickButton"),
                    s_dpad: sel(c"dpad"),
                    s_up: sel(c"up"),
                    s_down: sel(c"down"),
                    s_left: sel(c"left"),
                    s_right: sel(c"right"),
                    s_lstick: sel(c"leftThumbstick"),
                    s_rstick: sel(c"rightThumbstick"),
                    s_xaxis: sel(c"xAxis"),
                    s_yaxis: sel(c"yAxis"),
                }
            }
        }

        pub fn reports(&self) -> Vec<GcDeviceReport> {
            let mut out = Vec::new();
            if self.cls_gc.is_null() {
                return out;
            }
            unsafe {
                let arr = msg_ptr(self.cls_gc, self.s_controllers);
                let count = msg_usize(arr, self.s_count);
                for i in 0..count {
                    let ctrl = msg_ptr_at(arr, self.s_object_at, i);
                    let gp = msg_ptr(ctrl, self.s_extended);
                    if gp.is_null() {
                        continue;
                    }
                    let vendor = nsstring_to_rust(msg_ptr(ctrl, self.s_vendor));
                    let category = nsstring_to_rust(msg_ptr(ctrl, self.s_category));
                    let name = if !vendor.trim().is_empty() && vendor.trim() != "Controller" {
                        vendor.trim().to_owned()
                    } else if !category.trim().is_empty() {
                        format!("{} Controller", category.trim())
                    } else {
                        "Game Controller".to_owned()
                    };

                    let mut buttons = Vec::with_capacity(16);
                    let check_btn = |sel_btn: *mut c_void, btn: Button, out: &mut Vec<Button>| {
                        let b = msg_ptr(gp, sel_btn);
                        if !b.is_null() && (msg_bool(b, self.s_is_pressed) || msg_f32(b, self.s_value) > 0.5) {
                            out.push(btn);
                        }
                    };
                    check_btn(self.s_btn_a, Button::South, &mut buttons);
                    check_btn(self.s_btn_b, Button::East, &mut buttons);
                    check_btn(self.s_btn_x, Button::West, &mut buttons);
                    check_btn(self.s_btn_y, Button::North, &mut buttons);
                    check_btn(self.s_l1, Button::LeftTrigger, &mut buttons);
                    check_btn(self.s_r1, Button::RightTrigger, &mut buttons);
                    check_btn(self.s_l2, Button::LeftTrigger2, &mut buttons);
                    check_btn(self.s_r2, Button::RightTrigger2, &mut buttons);
                    check_btn(self.s_menu, Button::Start, &mut buttons);
                    check_btn(self.s_options, Button::Select, &mut buttons);
                    check_btn(self.s_home, Button::Mode, &mut buttons);
                    check_btn(self.s_l3, Button::LeftThumb, &mut buttons);
                    check_btn(self.s_r3, Button::RightThumb, &mut buttons);

                    let dpad = msg_ptr(gp, self.s_dpad);
                    if !dpad.is_null() {
                        for (s_dir, btn) in [
                            (self.s_up, Button::DPadUp),
                            (self.s_down, Button::DPadDown),
                            (self.s_left, Button::DPadLeft),
                            (self.s_right, Button::DPadRight),
                        ] {
                            let d = msg_ptr(dpad, s_dir);
                            if !d.is_null() && msg_bool(d, self.s_is_pressed) {
                                buttons.push(btn);
                            }
                        }
                    }

                    let read_stick = |sel_stick: *mut c_void| -> [f32; 2] {
                        let st = msg_ptr(gp, sel_stick);
                        if st.is_null() {
                            return [0.0, 0.0];
                        }
                        let x = msg_f32(msg_ptr(st, self.s_xaxis), self.s_value).clamp(-1.0, 1.0);
                        let y = msg_f32(msg_ptr(st, self.s_yaxis), self.s_value).clamp(-1.0, 1.0);
                        [x, y]
                    };
                    let left = read_stick(self.s_lstick);
                    let right = read_stick(self.s_rstick);

                    out.push(GcDeviceReport {
                        id: format!("gc-{i}"),
                        name,
                        category,
                        report: Report { buttons, left, right },
                    });
                }
            }
            out
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::GcDeviceReport;

    pub struct MacGameControllers;

    impl MacGameControllers {
        pub fn new() -> Self {
            Self
        }

        pub fn reports(&self) -> Vec<GcDeviceReport> {
            Vec::new()
        }
    }
}

pub use imp::MacGameControllers;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_gc_bridge_polls_safely() {
        let gc = MacGameControllers::new();
        let _reports = gc.reports();
    }
}
