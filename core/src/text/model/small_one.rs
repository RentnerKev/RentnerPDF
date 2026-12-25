//! A list that keeps a single entry without an allocation.

use std::ops::{Deref, DerefMut};

/// Inline storage for collections that almost always hold zero or one element
/// (runs, bidi paragraphs, lines, and line fragments), avoiding per-leaf heap
/// allocations and frees in large documents.
#[derive(Debug, Clone, Default)]
pub(crate) enum SmallOne<T> {
    #[default]
    Empty,
    One(T),
    Many(Vec<T>),
}

impl<T> SmallOne<T> {
    #[inline]
    pub(crate) fn as_slice(&self) -> &[T] {
        match self {
            Self::Empty => &[],
            Self::One(item) => std::slice::from_ref(item),
            Self::Many(items) => items.as_slice(),
        }
    }

    #[inline]
    pub(crate) fn as_mut_slice(&mut self) -> &mut [T] {
        match self {
            Self::Empty => &mut [],
            Self::One(item) => std::slice::from_mut(item),
            Self::Many(items) => items.as_mut_slice(),
        }
    }

    #[inline]
    pub(crate) fn push(&mut self, value: T) {
        match std::mem::take(self) {
            Self::Empty => *self = Self::One(value),
            Self::One(first) => *self = Self::Many(vec![first, value]),
            Self::Many(mut items) => {
                items.push(value);
                *self = Self::Many(items);
            }
        }
    }

    #[inline]
    pub(crate) fn from_slice(slice: &[T]) -> Self
    where
        T: Clone,
    {
        match slice {
            [] => Self::Empty,
            [one] => Self::One(one.clone()),
            many => Self::Many(many.to_vec()),
        }
    }

    #[inline]
    pub(crate) fn from_vec(mut items: Vec<T>) -> Self {
        match items.len() {
            0 => Self::Empty,
            1 => match items.pop() {
                Some(one) => Self::One(one),
                None => Self::Empty,
            },
            _ => Self::Many(items),
        }
    }
}

impl<T> Deref for SmallOne<T> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T> DerefMut for SmallOne<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        self.as_mut_slice()
    }
}

impl<T: PartialEq> PartialEq for SmallOne<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: Eq> Eq for SmallOne<T> {}

impl<T> From<Vec<T>> for SmallOne<T> {
    #[inline]
    fn from(items: Vec<T>) -> Self {
        Self::from_vec(items)
    }
}

impl<T> FromIterator<T> for SmallOne<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut iter = iter.into_iter();
        let Some(first) = iter.next() else {
            return Self::Empty;
        };
        let Some(second) = iter.next() else {
            return Self::One(first);
        };
        let (lower, _) = iter.size_hint();
        let mut items = Vec::with_capacity(2 + lower);
        items.push(first);
        items.push(second);
        items.extend(iter);
        Self::Many(items)
    }
}

impl<'a, T> IntoIterator for &'a SmallOne<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl<'a, T> IntoIterator for &'a mut SmallOne<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_mut_slice().iter_mut()
    }
}
