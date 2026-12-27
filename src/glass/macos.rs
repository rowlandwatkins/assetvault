//! Minimal AppKit host for the optional Image Browser navigation material.

use super::{glass_region, native_y};
use gpui_kit::{Bounds, Pixels, Window};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization as _, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSAutoresizingMaskOptions, NSGlassEffectView, NSGlassEffectViewStyle, NSView,
    NSWindowOrderingMode, NSWorkspace,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::Cell;

fn renderer_view(window: &Window) -> Option<Retained<NSView>> {
    let _ = MainThreadMarker::new()?;
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // SAFETY: the raw handle belongs to the live GPUI window borrow. AppKit is
    // called on the main thread and the view is retained before that borrow ends.
    unsafe { Retained::retain(handle.ns_view.as_ptr().cast::<NSView>()) }
}

fn parent_view(view: &NSView) -> Option<Retained<NSView>> {
    // SAFETY: the renderer is retained on the main thread. AppKit hierarchy is
    // only mutated on that thread, and the returned superview is retained.
    unsafe { view.superview() }
}

pub(super) fn system_glass_available(window: &Window) -> bool {
    if MainThreadMarker::new().is_none() || AnyClass::get(c"NSGlassEffectView").is_none() {
        return false;
    }
    let workspace = NSWorkspace::sharedWorkspace();
    if workspace.accessibilityDisplayShouldReduceTransparency()
        || workspace.accessibilityDisplayShouldIncreaseContrast()
    {
        return false;
    }
    renderer_view(window).is_some_and(|view| parent_view(&view).is_some())
}

/// One retained native underlay per AssetVault window. There is no global frame
/// list: GPUI owns this value and drops it with the window's view hierarchy.
pub(crate) struct NavigationGlass {
    renderer: Retained<NSView>,
    parent: Retained<NSView>,
    host: Retained<NSView>,
    glass: Retained<NSGlassEffectView>,
    last_frame: Cell<Option<CGRect>>,
    last_dark: Cell<Option<bool>>,
    visible: Cell<bool>,
}

impl NavigationGlass {
    pub(crate) fn new(window: &Window) -> Result<Self, String> {
        let mtm = MainThreadMarker::new()
            .ok_or_else(|| "AppKit glass requires the main thread".to_string())?;
        if AnyClass::get(c"NSGlassEffectView").is_none() {
            return Err("NSGlassEffectView requires macOS 26 or newer".into());
        }
        let renderer = renderer_view(window)
            .ok_or_else(|| "The GPUI AppKit renderer is unavailable".to_string())?;
        let parent = parent_view(&renderer)
            .ok_or_else(|| "The GPUI renderer has no parent view".to_string())?;
        let host = NSView::new(mtm);
        // Manual frames must not generate constraints; otherwise AppKit can
        // clamp later window resizes to the host's fitting size.
        host.setTranslatesAutoresizingMaskIntoConstraints(false);
        host.setClipsToBounds(true);
        host.setHidden(true);
        let resizing = NSAutoresizingMaskOptions::ViewWidthSizable
            | NSAutoresizingMaskOptions::ViewHeightSizable;
        host.setAutoresizingMask(resizing);
        let glass = NSGlassEffectView::new(mtm);
        glass.setTranslatesAutoresizingMaskIntoConstraints(false);
        glass.setStyle(NSGlassEffectViewStyle::Regular);
        glass.setCornerRadius(0.);
        glass.setAutoresizingMask(resizing);
        host.addSubview(&glass);
        parent.addSubview_positioned_relativeTo(
            &host,
            NSWindowOrderingMode::Below,
            Some(&renderer),
        );
        Ok(Self {
            renderer,
            parent,
            host,
            glass,
            last_frame: Cell::new(None),
            last_dark: Cell::new(None),
            visible: Cell::new(false),
        })
    }

    pub(crate) fn hide(&self) {
        if self.visible.replace(false) {
            self.host.setHidden(true);
        }
    }

    pub(crate) fn update(
        &self,
        bounds: Bounds<Pixels>,
        visible: Bounds<Pixels>,
        width: f32,
        dark: bool,
    ) {
        let Some(region) = glass_region(bounds, visible, width) else {
            self.hide();
            return;
        };
        let x = f64::from(region.origin.x.as_f32());
        let y = region.origin.y.as_f32();
        let w = f64::from(region.size.width.as_f32());
        let h = f64::from(region.size.height.as_f32());
        let renderer_height = self.renderer.bounds().size.height as f32;
        let rect = CGRect::new(
            CGPoint::new(
                x,
                native_y(renderer_height, y, h as f32, self.renderer.isFlipped()),
            ),
            CGSize::new(w, h),
        );
        let frame = self.parent.convertRect_fromView(rect, Some(&self.renderer));
        if self.last_frame.get() != Some(frame) {
            self.host.setFrame(frame);
            self.glass.setFrame(self.host.bounds());
            self.last_frame.set(Some(frame));
        }
        if self.last_dark.get() != Some(dark) {
            // SAFETY: these are immutable AppKit appearance-name constants.
            let name = unsafe {
                if dark {
                    NSAppearanceNameDarkAqua
                } else {
                    NSAppearanceNameAqua
                }
            };
            if let Some(appearance) = NSAppearance::appearanceNamed(name) {
                self.host.setAppearance(Some(&appearance));
            }
            self.last_dark.set(Some(dark));
        }
        if !self.visible.replace(true) {
            self.host.setHidden(false);
        }
    }
}

impl Drop for NavigationGlass {
    fn drop(&mut self) {
        // GPUI elements and their closures are destroyed on the main thread.
        // Removing the host also releases AppKit's retain on its glass subtree.
        self.host.removeFromSuperview();
    }
}
