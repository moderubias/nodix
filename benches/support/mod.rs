use nodix::memory::*;

pub const LIMITS: Limits = Limits {
    nodes: 4,
    arcs: 32,
    scores: 32,
    depth: 3,
};
pub const SHAPES: [&str; 4] = ["chain", "hub", "random", "periodic"];
pub const SEED: u64 = 0x5EED_0137;

pub struct Table {
    pub revision: Revision,
    pub features: Vec<[f64; 4]>,
}

impl FeatureSource for Table {
    type Feature = [f64; 4];
    fn revision(&self) -> Revision {
        self.revision
    }
    fn get(&self, id: NodeId, expected: FeatureRef) -> Result<(FeatureRef, &[f64; 4]), Error> {
        let row = self
            .features
            .get(id.number() as usize)
            .ok_or(Error::UnknownNode(id))?;
        let actual = FeatureRef {
            key: id.number(),
            version: 1,
        };
        if expected != actual {
            return Err(Error::WrongFeature(id));
        }
        Ok((actual, row))
    }
}

pub struct Fixture {
    pub history: Journal<u64, u8>,
    pub table: Table,
    pub start: NodeId,
}

pub fn build(shape: &str, n: usize) -> Fixture {
    assert!(n >= 128);
    let mut history = Journal::new().unwrap();
    let mut features = Vec::with_capacity(n);
    let mut rng = SEED;
    let graph = history.revision().graph();
    let node = |i| NodeId::new(graph, i);
    for j in 0..n as u64 {
        let (_, v) = history
            .commit(|edit| {
                let v = edit.insert(j, FeatureRef { key: j, version: 1 }, j as i64)?;
                if j > 0 {
                    if shape == "hub" {
                        edit.connect(node(0), v, 0, 1.)?;
                    } else {
                        edit.connect(v, node(j - 1), 0, 1.)?;
                    }
                }
                if shape == "random" && j > 1 {
                    rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                    edit.connect(v, node((rng >> 16) % (j - 1)), 1, 0.5)?;
                }
                if shape == "periodic" && j >= 12 {
                    edit.connect(v, node(j - 12), 1, 0.5)?;
                }
                Ok(v)
            })
            .unwrap();
        assert_eq!(v.number(), j);
        features.push([(j % 31) as f64, 1., 2., 3.]);
    }
    let table = Table {
        revision: history.revision(),
        features,
    };
    let start = node(if shape == "hub" { 0 } else { 63 });
    Fixture {
        history,
        table,
        start,
    }
}

pub fn select(graph: &impl SearchGraph<Kind = u8>, fixture: &Fixture) -> Selection<u8> {
    Search::new(LIMITS)
        .best_first(
            graph,
            fixture.start,
            |_| true,
            &fixture.table,
            |_, x| Ok(x[0]),
        )
        .unwrap()
}
