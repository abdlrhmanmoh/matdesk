//! Content-keyed results: what a value is computed from, never what it is called.
use crate::{BinaryOp, Node, pbr::Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt::Write,
    hash::{BuildHasher, Hash, Hasher, RandomState},
    sync::Arc,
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
    pub fn sweep(&mut self, live: impl Iterator<Item = u64>) {
        if self.ids.len() <= self.limit {
            return;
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

/// Highest retention weight; also given to values too small to be worth evicting.
const KEEP: u64 = 64;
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
            floor: 0,
            clock: 0,
            bytes: 0,
            budget: 512 * 1024 * 1024,
        }
    }
}
impl Cache {
    pub fn get(&self, key: Key) -> Option<&Arc<Value>> {
        self.entries.get(&key).map(|e| &e.value)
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
            let cost = if entry.value.compact() { KEEP } else { cost };
            entry.rank = (self.floor + cost, self.clock);
            self.queue.insert(entry.rank, key);
        }
    }
    pub fn record(&mut self, key: Key, value: &Arc<Value>, cost: u64) {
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

impl Node {
    /// Rough time to recompute relative to memory held: 1 is simple arithmetic, 16 a
    /// distance transform. Only decides what to evict, so estimates are fine.
    pub(crate) fn cost(&self) -> u64 {
        let cost = match self {
            Self::Curve { .. } => KEEP,
            Self::PixelProcessor { program, .. } | Self::PatternProcessor { program, .. } => {
                8 + program.len() as u64 * 4
            }
            Self::Bitmap(_) => 8,
            Self::Splatter { .. } => 32,
            Self::GridLayout { .. } | Self::SobelNormal { .. } | Self::NormalCombine { .. } => 8,
            Self::Cells { .. }
            | Self::Blur { .. }
            | Self::Distance { .. }
            | Self::Bevel { .. }
            | Self::AdvancedBevel { .. }
            | Self::NearestSource { .. }
            | Self::CurveMap { .. }
            | Self::Stroke { .. } => 16,
            Self::DirectionalBlur { samples, .. } => 4 + 8 * u64::from(*samples),
            Self::FlowWarp { steps, .. } => 4 + 8 * u64::from(*steps),
            Self::AxialEdges { width, .. } => 4 * u64::from(*width),
            Self::GradientNoise { octaves, .. } => 12 * u64::from(*octaves),
            Self::AspectNormal { .. } => 8,
            Self::Fbm { octaves, .. } => 4 * u64::from(*octaves),
            Self::SlopeBlur { samples, .. } | Self::SlopeExtrema { samples, .. } => {
                4 + 2 * u64::from(*samples)
            }
            Self::RegionGradient { .. } | Self::RegionMap { .. } => 16,
            Self::RegionArea { .. } | Self::RegionStat { .. } => 4,
            Self::FloodFill { .. }
            | Self::Binary {
                op: BinaryOp::Power,
                ..
            } => 8,
            Self::NormalMix { .. }
            | Self::HeightMask { .. }
            | Self::Wave { .. }
            | Self::Noise(_)
            | Self::Warp { .. }
            | Self::DirectionalWarp { .. }
            | Self::SlopeWarp { .. }
            | Self::AspectRelief { ao: true, .. }
            | Self::Ao { .. } => 4,
            _ if self.resample().is_some() => 4,
            _ => 1,
        };
        cost.min(KEEP)
    }
}

/// Retention weight of a value the caller asked for by name: with it cached, none of
/// its ancestors are needed.
pub(crate) const TARGET: u64 = KEEP;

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
        table.sweep([b].into_iter());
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
