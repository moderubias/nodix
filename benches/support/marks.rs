//! Experimental comparison, kept separate from the public traversal.
use nodix::prelude::*;

#[derive(Default)]
pub struct BitBfs {
    order: Vec<u32>,
    marks: Vec<u64>,
}

impl BitBfs {
    pub fn run(&mut self, g: &impl Dense, start: u32) -> Result<&[u32], InvalidNode> {
        let count = g.node_count();
        if start >= count {
            return Err(InvalidNode { node: start, count });
        }
        self.marks.clear();
        self.marks.resize((count as usize).div_ceil(64), 0);
        self.order.clear();
        self.order.reserve(count as usize);
        self.order.push(start);
        self.marks[start as usize / 64] |= 1 << (start % 64);
        let mut i = 0;
        while i < self.order.len() {
            let u = self.order[i];
            i += 1;
            for v in g.neighbors(u) {
                if v >= count {
                    return Err(InvalidNode { node: v, count });
                }
                let mask = 1u64 << (v % 64);
                let word = &mut self.marks[v as usize / 64];
                if *word & mask == 0 {
                    *word |= mask;
                    self.order.push(v);
                }
            }
        }
        Ok(&self.order)
    }
}
