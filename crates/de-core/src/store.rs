use std::any::{Any, TypeId};
use std::collections::HashMap;

/// Type-indexed singleton store shared across all open windows in a [`crate::ShellApp`].
///
/// [`crate::Monitors`] and [`crate::ImageCache`] are seeded automatically when the runtime
/// boots. Application code can store any `'static` state (theme settings, media snapshots,
/// counters) and call [`crate::ShellCtx::mark_store_changed`] after mutating it.
///
/// # Example
/// ```rust
/// use de_core::SharedStore;
///
/// #[derive(Default)]
/// struct Volume(f32);
///
/// let mut store = SharedStore::new();
/// store.insert(Volume(0.75));
/// assert_eq!(store.get::<Volume>().unwrap().0, 0.75);
///
/// store.get_mut::<Volume>().unwrap().0 = 0.5;
/// assert_eq!(store.get::<Volume>().unwrap().0, 0.5);
/// ```
#[derive(Default)]
pub struct SharedStore {
    values: HashMap<TypeId, Box<dyn Any>>,
}

impl SharedStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert<T: 'static>(&mut self, value: T) -> Option<T> {
        self.values
            .insert(TypeId::of::<T>(), Box::new(value))
            .and_then(|prev| prev.downcast::<T>().ok().map(|b| *b))
    }

    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.values.get(&TypeId::of::<T>())?.downcast_ref::<T>()
    }

    pub fn get_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.values.get_mut(&TypeId::of::<T>())?.downcast_mut::<T>()
    }

    pub fn get_or_insert_with<T: 'static>(&mut self, f: impl FnOnce() -> T) -> &mut T {
        self.values
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(f()))
            .downcast_mut::<T>()
            .expect("TypeId matched stored value")
    }

    pub fn get_or_default<T: Default + 'static>(&mut self) -> &mut T {
        self.get_or_insert_with(T::default)
    }

    pub fn remove<T: 'static>(&mut self) -> Option<T> {
        self.values
            .remove(&TypeId::of::<T>())
            .and_then(|v| v.downcast::<T>().ok().map(|b| *b))
    }

    pub fn contains<T: 'static>(&self) -> bool {
        self.values.contains_key(&TypeId::of::<T>())
    }
}
