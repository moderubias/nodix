//! Kruskal forest. Union by size and the elder rule are independent.
pub(crate) struct Forest {
    parent: Vec<u32>,
    size: Vec<u32>,
    elder: Vec<u32>,
}

impl Forest {
    pub fn new(n: u32) -> Self {
        Self {
            parent: (0..n).collect(),
            size: vec![1; n as usize],
            elder: (0..n).collect(),
        }
    }

    fn root(&mut self, mut u: u32) -> usize {
        while self.parent[u as usize] != u {
            let p = self.parent[u as usize];
            self.parent[u as usize] = self.parent[p as usize];
            u = self.parent[u as usize];
        }
        u as usize
    }

    /// Return the disappearing component's elder, or None for a cycle edge.
    pub fn join(&mut self, u: u32, v: u32, birth: impl Fn(u32) -> f64) -> Option<u32> {
        let (mut a, mut b) = (self.root(u), self.root(v));
        if a == b {
            return None;
        }
        if self.size[a] < self.size[b] {
            std::mem::swap(&mut a, &mut b);
        }
        self.parent[b] = a as u32;
        self.size[a] += self.size[b];
        let (x, y) = (self.elder[a], self.elder[b]);
        if (birth(x), x) <= (birth(y), y) {
            Some(y)
        } else {
            self.elder[a] = y;
            Some(x)
        }
    }

    pub fn roots(&self) -> impl Iterator<Item = u32> + '_ {
        self.parent
            .iter()
            .enumerate()
            .filter(|&(i, &p)| i == p as usize)
            .map(|(i, _)| self.elder[i])
    }
}
