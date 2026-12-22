use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NonEmpty<T> {
    head: T,
    tail: Vec<T>,
}

impl<T> NonEmpty<T> {
    pub fn one(head: T) -> Self {
        Self {
            head,
            tail: Vec::new(),
        }
    }

    pub fn from_vec(items: Vec<T>) -> Option<Self> {
        let mut items = items.into_iter();

        Some(Self {
            head: items.next()?,
            tail: items.collect(),
        })
    }

    pub fn map<U>(&self, each: impl Fn(&T) -> U) -> NonEmpty<U> {
        NonEmpty {
            head: each(&self.head),
            tail: self.tail.iter().map(each).collect(),
        }
    }

    pub fn try_map<U, E>(&self, each: impl Fn(&T) -> Result<U, E>) -> Result<NonEmpty<U>, E> {
        Ok(NonEmpty {
            head: each(&self.head)?,
            tail: self.tail.iter().map(&each).collect::<Result<_, E>>()?,
        })
    }

    pub fn distinct(self) -> Self
    where
        T: Ord,
    {
        let mut head = self.head;
        let mut tail = self.tail;

        for item in &mut tail {
            if *item < head {
                std::mem::swap(&mut head, item);
            }
        }

        tail.retain(|item| *item != head);
        tail.sort();
        tail.dedup();

        Self { head, tail }
    }

    pub fn into_vec(self) -> Vec<T> {
        std::iter::once(self.head).chain(self.tail).collect()
    }

    pub fn len(&self) -> std::num::NonZeroUsize {
        std::num::NonZeroUsize::MIN.saturating_add(self.tail.len())
    }

    pub fn first(&self) -> &T {
        &self.head
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        match index.checked_sub(1) {
            None => Some(&self.head),
            Some(rest) => self.tail.get(rest),
        }
    }

    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        match index.checked_sub(1) {
            None => Some(&mut self.head),
            Some(rest) => self.tail.get_mut(rest),
        }
    }

    pub fn get_or_last(&self, index: usize) -> (usize, &T) {
        let index = index.min(self.tail.len());

        (index, self.get(index).unwrap_or(&self.head))
    }

    pub fn contains(&self, item: &T) -> bool
    where
        T: PartialEq,
    {
        self.iter().any(|known| known == item)
    }

    pub fn push(&mut self, item: T) {
        self.tail.push(item);
    }

    pub fn swap(&mut self, a: usize, b: usize) {
        match (a.min(b), a.max(b)) {
            (low, high) if low == high => {}
            (0, high) => {
                if let Some(other) = self.tail.get_mut(high - 1) {
                    std::mem::swap(&mut self.head, other);
                }
            }
            (low, high) if high <= self.tail.len() => self.tail.swap(low - 1, high - 1),
            _ => {}
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        std::iter::once(&self.head).chain(self.tail.iter())
    }
}

impl<T: Serialize> Serialize for NonEmpty<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for NonEmpty<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        NonEmpty::from_vec(Vec::deserialize(deserializer)?)
            .ok_or_else(|| serde::de::Error::custom("expected at least one value"))
    }
}
