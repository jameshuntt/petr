//! Model test of `KeyedArena` and `PagedKeyedArena`.
//!
//! Guarantees checked after every step of a random run of insert, remove, refresh, set_tag,
//! clear and reset:
//! * identity: every handle the model holds as live resolves to the value it was issued for;
//! * no revival: every handle that was ever ended (removed, refreshed, retagged, cleared) is
//!   refused, at every later step;
//! * no pair of slot index and generation is issued twice, `clear` included;
//! * `len()` is the number of live values;
//! * ownership: every value is dropped exactly once, and none while it is live.
use petr_collections::{KeyedArena, PagedKeyedArena};
use petr_core::{Key, PortHint, ProphecyBits, SelectorWord};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

const SEEDS: u64 = if cfg!(miri) { 1 } else { 40 };
const STEPS: u32 = if cfg!(miri) { 60 } else { 400 };

/// Writes down its number when it is dropped. Three low bits are free on every target.
#[repr(align(8))]
struct Tracked {
    id: u64,
    drops: Rc<RefCell<Vec<u64>>>,
}
impl Drop for Tracked {
    fn drop(&mut self) {
        self.drops.borrow_mut().push(self.id);
    }
}

fn prophecy() -> ProphecyBits {
    ProphecyBits {
        maybe_zero: false,
        maybe_empty: false,
        hot: false,
        skip_hint: false,
        port_hint: PortHint::Integer,
    }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

macro_rules! model_run {
    ($name:ident, $arena:ty, $reset:expr) => {
        #[test]
        fn $name() {
            for seed in 1..=SEEDS {
                let mut rng = Lcg(seed);
                let drops = Rc::new(RefCell::new(Vec::new()));
                let mut arena: $arena = <$arena>::with_key(Key::from_seed(seed));
                let mut live = Vec::new(); // (handle, id)
                let mut dead = Vec::new(); // handles that must never work again
                let mut issued = HashSet::new(); // (index, generation)
                let mut gone = HashSet::new(); // ids the model has given up
                let mut next_id = 0u64;
                for _step in 0..STEPS {
                    match rng.next(100) {
                        0..=44 => {
                            let id = next_id;
                            next_id += 1;
                            let tag = rng.next(8) as usize;
                            let h = arena
                                .insert(
                                    Tracked {
                                        id,
                                        drops: drops.clone(),
                                    },
                                    tag,
                                    SelectorWord::new(1, 2, id as u8),
                                    prophecy(),
                                )
                                .expect("insert");
                            assert!(
                                issued.insert((h.index(), h.generation())),
                                "index and generation issued twice"
                            );
                            live.push((h, id));
                        }
                        45..=69 if !live.is_empty() => {
                            let (h, id) = live.swap_remove(rng.next(live.len() as u64) as usize);
                            let v = arena.remove(h).expect("remove live");
                            assert_eq!(v.id, id);
                            drop(v);
                            gone.insert(id);
                            dead.push(h);
                        }
                        70..=79 if !live.is_empty() => {
                            let i = rng.next(live.len() as u64) as usize;
                            let old = live[i].0;
                            let new = arena.refresh_generation(old).expect("refresh");
                            assert!(
                                issued.insert((new.index(), new.generation())),
                                "refresh reissued a pair"
                            );
                            live[i].0 = new;
                            dead.push(old);
                        }
                        80..=89 if !live.is_empty() => {
                            let i = rng.next(live.len() as u64) as usize;
                            let old = live[i].0;
                            let tag = (old.tag() + 1) % 8;
                            let new = arena.set_tag(old, tag).expect("set_tag");
                            assert_eq!(new.tag(), tag);
                            live[i].0 = new;
                            dead.push(old);
                        }
                        90..=92 => {
                            let reset: fn(&mut $arena) = $reset;
                            reset(&mut arena);
                            for (h, id) in live.drain(..) {
                                dead.push(h);
                                gone.insert(id);
                            }
                        }
                        _ => {}
                    }
                    assert_eq!(arena.len(), live.len());
                    for (h, id) in &live {
                        assert_eq!(arena.get(*h).expect("live handle resolves").id, *id);
                    }
                    for h in &dead {
                        assert!(arena.get(*h).is_err(), "an ended handle resolves again");
                        assert!(!arena.contains(*h));
                    }
                    let d = drops.borrow();
                    let set: HashSet<u64> = d.iter().copied().collect();
                    assert_eq!(set.len(), d.len(), "a value was dropped twice");
                    assert_eq!(set, gone, "dropped values are not exactly the ended ones");
                }
                let all: HashSet<u64> = (0..next_id).collect();
                drop(arena);
                let d = drops.borrow();
                assert_eq!(
                    d.len() as u64,
                    next_id,
                    "every value dropped exactly once at the end"
                );
                assert_eq!(d.iter().copied().collect::<HashSet<_>>(), all);
            }
        }
    };
}

model_run!(keyed_arena_follows_the_model, KeyedArena<Tracked, 3>, |a| a.clear());
model_run!(paged_arena_clear_follows_the_model, PagedKeyedArena<Tracked, 3, 4>, |a| a.clear());
model_run!(paged_arena_reset_follows_the_model, PagedKeyedArena<Tracked, 3, 4>, |a| a.reset_retain_pages());

/// A handle of one arena is refused by another arena with a different key.
#[test]
fn another_arena_refuses_the_handle() {
    #[repr(align(8))]
    struct Aligned;
    let mut a = KeyedArena::<Aligned, 3>::with_key(Key::from_seed(1));
    let mut b = KeyedArena::<Aligned, 3>::with_key(Key::from_seed(2));
    let from_a = a
        .insert(Aligned, 0, SelectorWord::new(0, 0, 0), prophecy())
        .unwrap();
    b.insert(Aligned, 0, SelectorWord::new(0, 0, 0), prophecy())
        .unwrap();
    assert!(b.get(from_a).is_err());
}
