//! Link-cut forest for edge exchanges. Each live tree edge has its own node.
//! Slots are reused, so even a dense input needs fewer than 2V live nodes.
//! Index zero is a sentinel; vertices have key zero and an edge has rank + 1.

#[derive(Default, Clone, Copy)]
struct Node {
    child: [usize; 2],
    parent: usize,
    reverse: bool,
    key: u32,
    peak: usize,
}

pub(crate) struct DynamicTree {
    nodes: Vec<Node>,
    path: Vec<usize>,
}

impl DynamicTree {
    pub fn new(count: u32) -> Self {
        Self {
            nodes: vec![Node::default(); count as usize + 1],
            path: Vec::new(),
        }
    }

    /// Insert the edge. For a cycle, first remove and return the highest
    /// ranked edge on the unique tree path between its endpoints.
    pub fn insert(&mut self, u: u32, v: u32, rank: u32, joins: bool) -> Option<u32> {
        let (u, v) = (u as usize + 1, v as usize + 1);
        let (slot, removed) = if joins {
            self.nodes.push(Node::default());
            (self.nodes.len() - 1, None)
        } else {
            self.make_root(u);
            self.expose(v);
            let e = self.nodes[v].peak;
            self.splay(e);
            // Both incidences of e are on the exposed path. Splitting at
            // this edge node cuts both without walking the path.
            for side in self.nodes[e].child {
                debug_assert_ne!(side, 0);
                self.nodes[side].parent = 0;
            }
            (e, Some(self.nodes[e].key - 1))
        };
        self.nodes[slot] = Node {
            key: rank + 1,
            peak: slot,
            parent: v,
            ..Node::default()
        };
        self.make_root(u);
        self.nodes[u].parent = slot;
        removed
    }

    fn is_root(&self, x: usize) -> bool {
        let parent = self.nodes[x].parent;
        parent == 0 || !self.nodes[parent].child.contains(&x)
    }

    fn update(&mut self, x: usize) {
        let mut peak = x;
        for side in self.nodes[x].child {
            let other = self.nodes[side].peak;
            if self.nodes[other].key > self.nodes[peak].key {
                peak = other;
            }
        }
        self.nodes[x].peak = peak;
    }

    fn flip(&mut self, x: usize) {
        if x != 0 {
            self.nodes[x].child.swap(0, 1);
            self.nodes[x].reverse ^= true;
        }
    }

    fn rotate(&mut self, x: usize) {
        let p = self.nodes[x].parent;
        let g = self.nodes[p].parent;
        let side = usize::from(self.nodes[p].child[1] == x);
        let moved = self.nodes[x].child[1 - side];
        if !self.is_root(p) {
            let branch = usize::from(self.nodes[g].child[1] == p);
            self.nodes[g].child[branch] = x;
        }
        self.nodes[x].parent = g;
        self.nodes[x].child[1 - side] = p;
        self.nodes[p].parent = x;
        self.nodes[p].child[side] = moved;
        if moved != 0 {
            self.nodes[moved].parent = p;
        }
        self.update(p);
        self.update(x);
    }

    fn splay(&mut self, x: usize) {
        let mut y = x;
        self.path.push(y);
        while !self.is_root(y) {
            y = self.nodes[y].parent;
            self.path.push(y);
        }
        while let Some(p) = self.path.pop() {
            if self.nodes[p].reverse {
                let [a, b] = self.nodes[p].child;
                self.flip(a);
                self.flip(b);
                self.nodes[p].reverse = false;
            }
        }
        while !self.is_root(x) {
            let p = self.nodes[x].parent;
            if !self.is_root(p) {
                let g = self.nodes[p].parent;
                let aligned = (self.nodes[p].child[1] == x) == (self.nodes[g].child[1] == p);
                self.rotate(if aligned { p } else { x });
            }
            self.rotate(x);
        }
    }

    fn expose(&mut self, x: usize) {
        let (mut current, mut last) = (x, 0);
        while current != 0 {
            self.splay(current);
            // The old preferred child keeps its path-parent pointer.
            self.nodes[current].child[1] = last;
            self.update(current);
            last = current;
            current = self.nodes[current].parent;
        }
        self.splay(x);
    }

    fn make_root(&mut self, x: usize) {
        self.expose(x);
        self.flip(x);
    }
}
