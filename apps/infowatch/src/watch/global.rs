//! Global state for the app's single UI task.

use core::cell::RefCell;

/// A lazily-filled global slot.
///
/// Pebble runs every app callback (ticks, AppMessages, layer redraws, service
/// events) on one task, so a `RefCell` is enough; overlapping borrows would
/// mean a callback re-entered itself, which panics instead of corrupting
/// state.
pub struct Global<T>(RefCell<Option<T>>);

// SAFETY: Pebble apps are single-threaded; all access happens on the app task.
unsafe impl<T> Sync for Global<T> {}

impl<T> Global<T> {
    pub const fn new() -> Self {
        Self(RefCell::new(None))
    }

    /// Store a value, replacing (and dropping) any previous one.
    pub fn set(&self, value: T) {
        let old = self.0.borrow_mut().replace(value);
        drop(old);
    }

    /// Remove and return the value.
    pub fn take(&self) -> Option<T> {
        self.0.borrow_mut().take()
    }

    /// Run `f` on the value, if one is set.
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.0.borrow_mut().as_mut().map(f)
    }
}

impl<T: Copy> Global<T> {
    /// Copy the value out, if one is set.
    pub fn get(&self) -> Option<T> {
        *self.0.borrow()
    }
}
