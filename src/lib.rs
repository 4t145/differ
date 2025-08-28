use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6},
    path::PathBuf,
    time::Duration,
};

pub trait Diff {
    fn is_unchanged(&self) -> bool;
}

pub trait Diffable {
    type Diff: Diff;
    fn diff(from: &Self, to: &Self) -> Self::Diff;
    fn merge(from: &mut Self, diff: Self::Diff);
}

pub struct SetDiff<T> {
    pub removed: Vec<T>,
    pub added: Vec<T>,
}

impl<T> Diff for SetDiff<T> {
    fn is_unchanged(&self) -> bool {
        self.removed.is_empty() && self.added.is_empty()
    }
}

impl<T> Diffable for HashSet<T>
where
    T: std::hash::Hash + Eq + Clone,
{
    type Diff = SetDiff<T>;

    fn diff(from: &Self, to: &Self) -> Self::Diff {
        let removed: Vec<T> = from.difference(to).cloned().collect();
        let added: Vec<T> = to.difference(from).cloned().collect();
        SetDiff { removed, added }
    }

    fn merge(from: &mut Self, diff: Self::Diff) {
        for item in diff.removed {
            from.remove(&item);
        }
        for item in diff.added {
            from.insert(item);
        }
    }
}

pub struct RecordDiff<K, V: Diffable> {
    pub removed: Vec<(K, V)>,
    pub added: Vec<(K, V)>,
    pub updated: Vec<(K, V::Diff)>,
}

impl<K, V: Diffable> Diff for RecordDiff<K, V> {
    fn is_unchanged(&self) -> bool {
        self.removed.is_empty() && self.added.is_empty() && self.updated.is_empty()
    }
}

impl<K, V> Diffable for HashMap<K, V>
where
    K: std::hash::Hash + Eq + Clone,
    V: PartialEq + Clone + Diffable,
{
    type Diff = RecordDiff<K, V>;

    fn diff(from: &Self, to: &Self) -> Self::Diff {
        let mut removed = Vec::new();
        let mut added = Vec::new();
        let mut updated = Vec::new();

        for (key, from_value) in from {
            if !to.contains_key(key) {
                removed.push((key.clone(), from_value.clone()));
            } else {
                if let Some(to_value) = to.get(key) {
                    if from_value != to_value {
                        let value_diff = V::diff(from_value, to_value);
                        if !value_diff.is_unchanged() {
                            updated.push((key.clone(), value_diff));
                        }
                    }
                }
            }
        }

        for (key, value) in to {
            if !from.contains_key(key) {
                added.push((key.clone(), value.clone()));
            }
        }

        RecordDiff {
            removed,
            added,
            updated,
        }
    }

    fn merge(from: &mut Self, diff: Self::Diff) {
        for (key, _) in diff.removed {
            from.remove(&key);
        }
        for (key, value) in diff.added {
            from.insert(key, value);
        }
        for (key, value) in diff.updated {
            from.entry(key).and_modify(|v| V::merge(v, value));
        }
    }
}

pub struct Reset<T>(pub Option<T>);

impl<T> Diff for Reset<T> {
    fn is_unchanged(&self) -> bool {
        self.0.is_none()
    }
}

macro_rules! unit_diffable {
    ($T: ty) => {
        impl $crate::Diffable for $T {
            type Diff = $crate::Reset<$T>;

            fn diff(_from: &Self, to: &Self) ->Self::Diff {
                $crate::Reset(Some(to.clone()))
            }

            fn merge(from: &mut Self, diff: Self::Diff) {
                if let Some(value) = diff.0 {
                    *from = value;
                }
            }
        }
    };
    (@types $($tys: ty)*) => {
        $(unit_diffable!($tys);)*
    };
}

unit_diffable!(@types String u8 i8 u16 i16 u32 i32 u64 i64 usize isize f32 f64 bool char );
// network
unit_diffable!(@types IpAddr SocketAddr Ipv4Addr Ipv6Addr SocketAddrV4 SocketAddrV6);

// fs
unit_diffable!(@types PathBuf);

pub enum OptionDiff<T: Diffable> {
    Set(T),
    Take,
    Update(T::Diff),
    RemainNone,
}

impl<T: Diffable> Diff for OptionDiff<T> {
    fn is_unchanged(&self) -> bool {
        match self {
            OptionDiff::Set(_) => false,
            OptionDiff::Take => false,
            OptionDiff::Update(diff) => diff.is_unchanged(),
            OptionDiff::RemainNone => true,
        }
    }
}

impl<T> Diffable for Option<T>
where
    T: Diffable + Clone,
{
    type Diff = OptionDiff<T>;

    fn diff(from: &Self, to: &Self) -> Self::Diff {
        match (from, to) {
            (Some(f), Some(t)) => OptionDiff::Update(T::diff(f, t)),
            (None, Some(t)) => OptionDiff::Set(t.clone()),
            (Some(_), None) => OptionDiff::Take,
            (None, None) => OptionDiff::RemainNone,
        }
    }

    fn merge(from: &mut Self, diff: Self::Diff) {
        match diff {
            OptionDiff::Set(t) => *from = Some(t),
            OptionDiff::Take => *from = None,
            OptionDiff::Update(d) => {
                if let Some(f) = from {
                    T::merge(f, d);
                }
            }
            OptionDiff::RemainNone => {
                *from = None;
            }
        }
    }
}

pub enum EnumUpdate<E, V> {
    UpdateVariant(V),
    Reset(Reset<E>),
}

impl<D: Diff> Diff for Box<D> {
    fn is_unchanged(&self) -> bool {
        self.as_ref().is_unchanged()
    }
}
/*
    Pointer
*/

impl<T: Diffable> Diffable for Box<T> {
    type Diff = Box<T::Diff>;

    fn diff(from: &Self, to: &Self) -> Self::Diff {
        Box::new(T::diff(&from, &to))
    }

    fn merge(from: &mut Self, diff: Self::Diff) {
        T::merge(from.as_mut(), *diff);
    }
}
