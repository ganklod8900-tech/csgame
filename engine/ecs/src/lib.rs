//! Generational entity handles and type-erased, packed sparse-set columns.
//! A query resolves types once, then iterates contiguous component storage.
use std::{
    any::{Any, TypeId},
    collections::HashMap,
};
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Entity {
    index: u32,
    generation: u32,
}
impl Entity {
    pub fn index(self) -> usize {
        self.index as usize
    }
}
struct Slot {
    generation: u32,
    live: bool,
}
trait Erased: Any + Send + Sync {
    fn any(&self) -> &dyn Any;
    fn any_mut(&mut self) -> &mut dyn Any;
    fn erase(&mut self, e: Entity);
}
struct Column<T> {
    sparse: Vec<usize>,
    entities: Vec<Entity>,
    data: Vec<T>,
}
impl<T> Column<T> {
    fn reserve(n: usize) -> Self {
        Self {
            sparse: Vec::with_capacity(n),
            entities: Vec::with_capacity(n),
            data: Vec::with_capacity(n),
        }
    }
    fn index(&self, e: Entity) -> Option<usize> {
        let i = *self.sparse.get(e.index())?;
        (self.entities.get(i) == Some(&e)).then_some(i)
    }
    fn insert(&mut self, e: Entity, value: T) -> Option<T> {
        if let Some(i) = self.index(e) {
            return Some(std::mem::replace(&mut self.data[i], value));
        }
        if self.sparse.len() <= e.index() {
            self.sparse.resize(e.index() + 1, usize::MAX)
        }
        self.sparse[e.index()] = self.data.len();
        self.data.push(value);
        self.entities.push(e);
        None
    }
    fn remove(&mut self, e: Entity) -> Option<T> {
        let i = self.index(e)?;
        self.sparse[e.index()] = usize::MAX;
        self.entities.swap_remove(i);
        if let Some(moved) = self.entities.get(i) {
            self.sparse[moved.index()] = i;
        }
        Some(self.data.swap_remove(i))
    }
}
impl<T: Send + Sync + 'static> Erased for Column<T> {
    fn any(&self) -> &dyn Any {
        self
    }
    fn any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn erase(&mut self, e: Entity) {
        self.remove(e);
    }
}
#[derive(Default)]
pub struct Registry {
    slots: Vec<Slot>,
    free: Vec<u32>,
    data: HashMap<TypeId, Box<dyn Erased>>,
}
impl Registry {
    pub fn with_capacity(n: usize) -> Self {
        Self {
            slots: Vec::with_capacity(n),
            free: Vec::with_capacity(n),
            data: HashMap::new(),
        }
    }
    pub fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn spawn(&mut self) -> Entity {
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            slot.live = true;
            Entity {
                index,
                generation: slot.generation,
            }
        } else {
            let index = u32::try_from(self.slots.len()).expect("entity id space exhausted");
            self.slots.push(Slot {
                generation: 1,
                live: true,
            });
            Entity {
                index,
                generation: 1,
            }
        }
    }
    pub fn alive(&self, e: Entity) -> bool {
        self.slots
            .get(e.index())
            .is_some_and(|s| s.live && s.generation == e.generation)
    }
    pub fn despawn(&mut self, e: Entity) -> bool {
        if !self.alive(e) {
            return false;
        }
        for col in self.data.values_mut() {
            col.erase(e)
        }
        let slot = &mut self.slots[e.index()];
        slot.live = false;
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(e.index);
        true
    }
    pub fn clear(&mut self) {
        for i in 0..self.slots.len() {
            self.despawn(Entity {
                index: i as u32,
                generation: self.slots[i].generation,
            });
        }
    }
    fn col<T: 'static>(&self) -> Option<&Column<T>> {
        self.data.get(&TypeId::of::<T>())?.any().downcast_ref()
    }
    fn col_mut<T: 'static>(&mut self) -> Option<&mut Column<T>> {
        self.data
            .get_mut(&TypeId::of::<T>())?
            .any_mut()
            .downcast_mut()
    }
    pub fn add<T: Send + Sync + 'static>(&mut self, e: Entity, value: T) -> bool {
        if !self.alive(e) {
            return false;
        }
        let n = self.slots.capacity();
        let col = self
            .data
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(Column::<T>::reserve(n)));
        col.any_mut()
            .downcast_mut::<Column<T>>()
            .unwrap()
            .insert(e, value);
        true
    }
    pub fn remove<T: 'static>(&mut self, e: Entity) -> Option<T> {
        self.col_mut::<T>()?.remove(e)
    }
    pub fn get<T: 'static>(&self, e: Entity) -> Option<&T> {
        let c = self.col::<T>()?;
        c.data.get(c.index(e)?)
    }
    pub fn get_mut<T: 'static>(&mut self, e: Entity) -> Option<&mut T> {
        let c = self.col_mut::<T>()?;
        let index = c.index(e)?;
        c.data.get_mut(index)
    }
    pub fn iter<T: 'static>(&self) -> impl Iterator<Item = (Entity, &T)> {
        self.col::<T>()
            .into_iter()
            .flat_map(|c| c.entities.iter().copied().zip(&c.data))
    }
    pub fn iter_mut<T: 'static>(&mut self) -> impl Iterator<Item = (Entity, &mut T)> {
        self.col_mut::<T>()
            .into_iter()
            .flat_map(|c| c.entities.iter().copied().zip(&mut c.data))
    }
    pub fn joined<A: 'static, B: 'static>(&self) -> impl Iterator<Item = (Entity, &A, &B)> {
        let b = self.col::<B>();
        self.iter::<A>().filter_map(move |(e, a)| {
            let b = b?;
            Some((e, a, &b.data[b.index(e)?]))
        })
    }
    pub fn update<A: 'static, B: 'static>(&mut self, mut fun: impl FnMut(Entity, &mut A, &mut B)) {
        assert_ne!(
            TypeId::of::<A>(),
            TypeId::of::<B>(),
            "overlapping mutable query"
        );
        let [Some(left), Some(right)] = self
            .data
            .get_disjoint_mut([&TypeId::of::<A>(), &TypeId::of::<B>()])
        else {
            return;
        };
        let left = left.any_mut().downcast_mut::<Column<A>>().unwrap();
        let right = right.any_mut().downcast_mut::<Column<B>>().unwrap();
        for (&e, a) in left.entities.iter().zip(&mut left.data) {
            if let Some(i) = right.index(e) {
                fun(e, a, &mut right.data[i]);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removal_patches_sparse_and_invalidates_old_id() {
        let mut r = Registry::with_capacity(80);
        let ids = (0..80)
            .map(|i| {
                let e = r.spawn();
                r.add(e, i);
                if i % 3 == 0 {
                    r.add(e, 1f32);
                }
                e
            })
            .collect::<Vec<_>>();
        for &id in ids.iter().step_by(2) {
            assert!(r.despawn(id));
            assert!(!r.despawn(id));
        }
        for _ in 0..40 {
            let e = r.spawn();
            r.add(e, 100);
        }
        for (i, &e) in ids.iter().enumerate() {
            if i % 2 == 0 {
                assert!(!r.add(e, 100));
                assert!(r.get::<i32>(e).is_none())
            } else {
                assert_eq!(*r.get::<i32>(e).unwrap(), i as i32);
            }
        }
        r.update::<i32, f32>(|_, v, f| *f += *v as f32);
        assert_eq!(r.joined::<i32, f32>().count(), 13);
        for (_, a, b) in r.joined::<i32, f32>() {
            assert_eq!(*b, *a as f32 + 1.)
        }
        r.clear();
        assert!(r.is_empty());
        assert_eq!(r.iter::<i32>().count(), 0);
    }
}
