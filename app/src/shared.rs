//! Data every window uses (history, bookmarks, settings, passwords,
//! downloads): one copy, shared by the windows of this process.

use std::cell::RefCell;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

/// One value shared by the windows. Everything runs on the UI thread, and
/// a window's handler finishes before another starts, so no two windows
/// ever hold a reference at the same time.
pub struct Shared<T>(Rc<RefCell<T>>);

impl<T> Shared<T> {
    pub fn new(v: T) -> Shared<T> {
        Shared(Rc::new(RefCell::new(v)))
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: single-threaded, and windows are handled one at a time
        // (see the type's comment): no other reference is alive.
        unsafe { &*self.0.as_ptr() }
    }
}

impl<T> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: as above.
        unsafe { &mut *self.0.as_ptr() }
    }
}
