//! Sparse binary reduction of cycle relations shared by flag and path homology.
use std::collections::BinaryHeap;

/// Relations use edge ranks, never edge IDs. All terms are below the pivot.
#[derive(Clone, Copy)]
pub(crate) enum Pivot {
    Tree,
    Cleared,
    Open,
    Triangle(u32, u32),
    Reduced(usize),
}

// Keep only the parity of each edge in a pending column. The heap indexes
// nonempty 64-edge blocks. No edge can accumulate an unbounded list of copies.
struct Support {
    words: Vec<u64>,
    listed: Vec<bool>,
    heap: BinaryHeap<u32>,
}

impl Support {
    fn new(m: usize) -> Self {
        let n = m.div_ceil(64);
        Self {
            words: vec![0; n],
            listed: vec![false; n],
            heap: BinaryHeap::new(),
        }
    }

    fn extend(&mut self, terms: impl IntoIterator<Item = u32>) {
        for p in terms {
            let i = (p >> 6) as usize;
            if !self.listed[i] {
                self.listed[i] = true;
                self.heap.push(i as u32);
            }
            self.words[i] ^= 1u64 << (p & 63);
        }
    }

    fn pop(&mut self) -> Option<u32> {
        while let Some(&block) = self.heap.peek() {
            let word = &mut self.words[block as usize];
            if *word != 0 {
                let bit = word.ilog2();
                *word ^= 1u64 << bit;
                return Some(64 * block + bit);
            }
            self.heap.pop();
            self.listed[block as usize] = false;
        }
        None
    }
}

pub(crate) struct Columns {
    pub pivots: Vec<Pivot>,
    reduced: Vec<Box<[u32]>>,
    pending: Support,
    keep_tree: bool,
}

impl Columns {
    pub fn new(m: usize, keep_tree: bool) -> Self {
        Self {
            pivots: Vec::with_capacity(m),
            reduced: Vec::new(),
            pending: Support::new(m),
            keep_tree,
        }
    }

    fn pop_odd(&mut self) -> Option<u32> {
        while let Some(p) = self.pending.pop() {
            if self.keep_tree || !matches!(self.pivots[p as usize], Pivot::Tree) {
                return Some(p);
            }
        }
        None
    }

    /// Insert a boundary and return a newly paired edge, if any.
    /// For short-path relations many later columns reuse the same paths.
    /// Normalize their entire tail to avoid long chains of substitutions.
    pub fn insert<const NORMALIZE: bool>(
        &mut self,
        sides: impl IntoIterator<Item = u32>,
        additions: &mut u64,
    ) -> Option<(u32, &[u32])> {
        let nonzero = |p: &u32| {
            !NORMALIZE || !matches!(self.pivots[*p as usize], Pivot::Tree | Pivot::Cleared)
        };
        self.pending.extend(sides.into_iter().filter(nonzero));
        let mut lead = None;
        let mut tail = Vec::new();
        while let Some(p) = self.pop_odd() {
            if !NORMALIZE && lead.is_some() {
                tail.push(p);
                continue;
            }
            match self.pivots[p as usize] {
                Pivot::Open => {
                    if lead.is_none() {
                        lead = Some(p);
                    } else {
                        tail.push(p);
                    }
                    continue;
                }
                Pivot::Triangle(a, b) => self.pending.extend([a, b]),
                Pivot::Reduced(id) => {
                    let others = self.reduced[id].iter().copied().filter(|&q| {
                        !NORMALIZE
                            || !matches!(self.pivots[q as usize], Pivot::Tree | Pivot::Cleared)
                    });
                    let mut others = others.peekable();
                    if NORMALIZE && others.peek().is_none() {
                        self.pivots[p as usize] = Pivot::Cleared;
                        continue;
                    }
                    self.pending.extend(others);
                }
                Pivot::Cleared => continue,
                // The maximal edge of a nonzero cycle always closes a path
                // of earlier edges, so it cannot be a Kruskal tree edge.
                Pivot::Tree => unreachable!("a tree edge cannot be a cycle pivot"),
            }
            *additions += 1;
        }
        let p = lead?;
        if NORMALIZE && tail.is_empty() {
            self.pivots[p as usize] = Pivot::Cleared;
            return Some((p, &[]));
        }
        self.pivots[p as usize] = Pivot::Reduced(self.reduced.len());
        self.reduced.push(tail.into_boxed_slice());
        Some((p, self.reduced.last().unwrap()))
    }
}
