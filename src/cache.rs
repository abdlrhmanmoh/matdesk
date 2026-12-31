//! Content-keyed results: what a value is computed from, never what it is called.
use crate::{Node, operation::KEEP, pbr::Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt::Write,
    hash::{BuildHasher, Hash, Hasher, RandomState},
    sync::Arc,
    time::Duration,
};

/// One operation with exact parameters and the ids of its inputs. Lookups compare all
/// of it, so a hash collision costs time but can never return another node's pixels.
#[derive(Debug)]
struct Shape {
    /// Input names are blank; their presence still tells optional inputs apart.
    node: Node,
    inputs: Vec<u64>,
}
impl PartialEq for Shape {
    fn eq(&self, other: &Self) -> bool {
        self.inputs == other.inputs && same(&self.node, &other.node)
    }
}
impl Eq for Shape {}
impl Hash for Shape {
    fn hash<H: Hasher>(&self, state: &mut H) {
        struct Text<'a, H>(&'a mut H);
        impl<H: Hasher> Write for Text<'_, H> {
            fn write_str(&mut self, s: &str) -> std::fmt::Result {
                self.0.write(s.as_bytes());
                Ok(())
            }
        }
        write!(Text(state), "{:?}", self.node).expect("infallible");
        self.inputs.hash(state);
    }
}

// f32 equality alone would confuse zeros of different sign.
fn same(a: &Node, b: &Node) -> bool {
    let bits = |n: &Node| n.parameters().into_iter().map(f32::to_bits);
    a == b && bits(a).eq(bits(b))
}

/// Assigns one id per distinct shape. Ids are never reused, so forgetting a shape can
/// only cost a recomputation.
#[derive(Debug, Default)]
pub(crate) struct Identities<S = RandomState> {
    ids: HashMap<Shape, u64, S>,
    next: u64,
    limit: usize,
}
impl<S: BuildHasher> Identities<S> {
    pub fn id(&mut self, node: &Node, inputs: Vec<u64>) -> u64 {
        let mut node = node.clone();
        node.inputs_mut().into_iter().for_each(String::clear);
        *self.ids.entry(Shape { node, inputs }).or_insert_with(|| {
            self.next += 1;
            self.next
        })
    }
    // A discarded source must not stay alive just because small cached
    // derivatives are retained. Losing its id can only cost a recomputation.
    pub fn discard_unused_bitmaps(&mut self, live: &HashSet<u64>) {
        self.ids
            .retain(|shape, id| !matches!(shape.node, Node::Bitmap(_)) || live.contains(id));
    }
    /// Occasionally forget shapes that neither `live` ids nor their ancestors use.
    /// Gives those that are left, or nothing when it is too early.
    pub fn sweep(&mut self, live: impl Iterator<Item = u64>) -> Option<HashSet<u64>> {
        if self.ids.len() <= self.limit {
            return None;
        }
        let mut live: HashSet<_> = live.collect();
        let mut newest_first: Vec<_> = self.ids.iter().map(|(shape, &id)| (id, shape)).collect();
        newest_first.sort_unstable_by_key(|(id, _)| std::cmp::Reverse(*id));
        // Inputs are always older than the shapes that use them.
        for (id, shape) in newest_first {
            if live.contains(&id) {
                live.extend(&shape.inputs);
            }
        }
        self.ids.retain(|_, id| live.contains(id));
        self.limit = (2 * self.ids.len()).max(1024);
        Some(live)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    pub id: u64,
    /// `None` for values that serve every resolution.
    pub dims: Option<[u32; 2]>,
}

#[derive(Debug, Clone)]
struct Entry {
    value: Arc<Value>,
    rank: (u64, u64),
}

/// What the warnings and estimates of a step need, kept longer than its value.
#[derive(Debug, Clone, Default)]
pub(crate) struct Seen {
    /// Words for a value without contrast.
    pub blank: Option<String>,
    /// It is even because what it reads is.
    pub meant: bool,
    /// Share outside 0..1 that fewer bits cut off.
    pub outside: f64,
    /// Time that it took to make.
    pub took: Duration,
}

/// Fixed cost of an entry besides its buffers, including its identity.
const OVERHEAD: usize = size_of::<Value>()
    + size_of::<(Key, Entry)>()
    + size_of::<((u64, u64), Key)>()
    + size_of::<(Shape, u64)>();

/// Successful results up to a byte budget. Eviction is GreedyDual-Size (Cao and Irani,
/// 1997): each use ranks an entry at the current floor plus its recompute cost per byte,
/// the lowest rank leaves first and raises the floor. Equal costs reduce to LRU.
#[derive(Clone, Debug)]
pub(crate) struct Cache {
    entries: HashMap<Key, Entry>,
    queue: BTreeMap<(u64, u64), Key>,
    /// Of every value made while the budget was above 0, also those that left.
    seen: HashMap<Key, Seen>,
    /// Contents that stay for now besides the budget, and their values.
    hold: HashSet<u64>,
    held: HashMap<Key, Arc<Value>>,
    floor: u64,
    clock: u64,
    bytes: usize,
    budget: usize,
}
impl Default for Cache {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            queue: BTreeMap::new(),
            seen: HashMap::new(),
            hold: HashSet::new(),
            held: HashMap::new(),
            floor: 0,
            clock: 0,
            bytes: 0,
            budget: 512 * 1024 * 1024,
        }
    }
}
impl Cache {
    pub fn get(&self, key: Key) -> Option<&Arc<Value>> {
        let entry = self.entries.get(&key).map(|e| &e.value);
        entry.or_else(|| self.held.get(&key))
    }
    /// Keep the values of these contents until the next call, charged to nobody.
    pub fn hold(&mut self, ids: HashSet<u64>) {
        self.held.retain(|key, _| ids.contains(&key.id));
        self.hold = ids;
    }
    pub fn seen(&self, key: Key) -> Option<&Seen> {
        self.seen.get(&key)
    }
    /// The first word stands: an alias has the key of its source.
    pub fn see(&mut self, key: Key, seen: Seen) {
        if self.budget > 0 || !self.hold.is_empty() {
            self.seen.entry(key).or_insert(seen);
        }
    }
    /// Forget what was seen of shapes that are forgotten.
    pub fn forget(&mut self, known: impl Fn(u64) -> bool) {
        self.seen.retain(|key, _| known(key.id));
    }
    pub fn ids(&self) -> impl Iterator<Item = u64> {
        self.entries.keys().map(|key| key.id)
    }
    pub fn bytes(&self) -> usize {
        self.bytes
    }
    pub fn clear(&mut self) {
        *self = Self {
            budget: self.budget,
            ..Self::default()
        }
    }
    pub fn set_budget(&mut self, bytes: usize) {
        self.budget = bytes;
        self.trim();
    }
    fn trim(&mut self) {
        while self.bytes > self.budget {
            let ((rank, _), key) = self.queue.pop_first().expect("charged entry");
            self.floor = rank;
            self.bytes -= weight(&self.entries.remove(&key).expect("queued entry").value);
        }
    }
    /// Refresh an existing entry.
    pub fn touch(&mut self, key: Key, cost: u64) {
        if let Some(entry) = self.entries.get_mut(&key) {
            self.queue.remove(&entry.rank);
            self.clock += 1;
            // Values too small to be worth evicting stay too.
            let cost = if entry.value.compact() { KEEP } else { cost };
            entry.rank = (self.floor + cost, self.clock);
            self.queue.insert(entry.rank, key);
        }
    }
    pub fn record(&mut self, key: Key, value: &Arc<Value>, cost: u64) {
        if self.hold.contains(&key.id) {
            self.held.insert(key, Arc::clone(value));
        }
        let weight = weight(value);
        if weight > self.budget {
            return;
        }
        if !self.entries.contains_key(&key) {
            self.bytes += weight;
            let (value, rank) = (Arc::clone(value), (0, 0));
            self.entries.insert(key, Entry { value, rank });
        }
        self.touch(key, cost);
        self.trim();
    }
}

fn weight(value: &Value) -> usize {
    value.buffer_bytes() + OVERHEAD
}

/// Retention weight of a value the caller asked for by name: with it cached, none of
/// its ancestors are needed. Large enough to outlast the run that makes it and a few more.
pub(crate) const TARGET: u64 = 1 << 13;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Field, Noise};

    /// Sends every shape to one bucket.
    #[derive(Default)]
    struct Collide;
    impl Hasher for Collide {
        fn finish(&self) -> u64 {
            7
        }
        fn write(&mut self, _: &[u8]) {}
    }
    impl BuildHasher for Collide {
        type Hasher = Self;
        fn build_hasher(&self) -> Self {
            Self
        }
    }

    #[test]
    fn colliding_hashes_never_share_an_identity() {
        let mut table = Identities::<Collide>::default();
        let s = || String::from("name");
        let noise = |seed| Node::Noise(Noise::new(seed, [4, 4]).unwrap());
        let layers = |patterns| Node::Splatter {
            layout: s(),
            background: s(),
            patterns,
            filter: crate::StampFilter::Bilinear,
            blend: crate::StampBlend::Over,
            vary: 0.,
        };
        let shapes = [
            (Node::Constant(0.), vec![]),
            (Node::Constant(-0.), vec![]),
            (Node::Constant(1.), vec![]),
            (noise(1), vec![]),
            (noise(2), vec![]),
            (Node::Add(s(), s()), vec![1, 2]),
            (Node::Add(s(), s()), vec![2, 1]),
            (Node::Multiply(s(), s()), vec![1, 2]),
            // Equal input lists with masks in different slots.
            (layers(vec![(s(), Some(s())), (s(), None)]), vec![1; 5]),
            (layers(vec![(s(), None), (s(), Some(s()))]), vec![1; 5]),
        ];
        let first: Vec<_> = shapes.iter().map(|(n, i)| table.id(n, i.clone())).collect();
        let unique: HashSet<_> = first.iter().collect();
        assert_eq!(unique.len(), shapes.len());
        for ((node, inputs), id) in shapes.iter().zip(first) {
            assert_eq!(table.id(node, inputs.clone()), id);
        }
        // Names are not part of the identity.
        let renamed = Node::Add("x".into(), "y".into());
        assert_eq!(table.id(&renamed, vec![1, 2]), 6);
    }

    #[test]
    fn sweep_keeps_ancestors_and_never_reuses_ids() {
        let mut table = Identities::<RandomState>::default();
        let invert = Node::Invert("a".into());
        let a = table.id(&Node::Constant(1.), vec![]);
        let b = table.id(&invert, vec![a]);
        let c = table.id(&Node::Constant(2.), vec![]);
        assert!(table.sweep([b].into_iter()).is_some());
        assert_eq!(table.id(&Node::Constant(1.), vec![]), a);
        assert_eq!(table.id(&invert, vec![a]), b);
        assert!(table.id(&Node::Constant(2.), vec![]) > c);
    }

    #[test]
    fn cheap_values_leave_first_and_unused_expensive_ones_age_out() {
        let value = || Arc::new(Value::Gray(Field::generate(50, 20, |i| i as f32).unwrap()));
        let key = |id| Key { id, dims: None };
        let mut cache = Cache::default();
        cache.set_budget(3 * weight(&value()));
        cache.record(key(1), &value(), 16);
        for id in 2..10 {
            cache.record(key(id), &value(), 1);
            assert!(cache.get(key(1)).is_some());
        }
        assert!(cache.get(key(9)).is_some() && cache.get(key(8)).is_some());
        assert!(cache.get(key(7)).is_none());
        for id in 10..60 {
            cache.record(key(id), &value(), 1);
        }
        assert!(cache.get(key(1)).is_none());
        assert_eq!(cache.bytes(), 3 * weight(&value()));
        assert_eq!(cache.entries.len(), cache.queue.len());
        cache.clear();
        assert_eq!((cache.bytes(), cache.entries.len()), (0, 0));
        cache.set_budget(0);
        cache.record(key(1), &value(), 16);
        assert!(cache.get(key(1)).is_none());
    }
}
