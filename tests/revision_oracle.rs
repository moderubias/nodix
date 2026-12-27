#![cfg(all(feature = "memory", feature = "csr"))]
//! Independent append log, vector rows, and linear ranked frontier.
//! The oracle does not call either Nodix traversal or journal replay.
use nodix::memory::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
enum Op {
    Add(i64),
    Replace(usize, i64),
    Arc(usize, usize, u8, i64),
    Weight(usize, u8, i64),
    DropEdge(usize),
    DropNode(usize),
}
#[derive(Default)]
struct Model {
    nodes: Vec<Option<i64>>,
    edges: Vec<Option<(usize, usize, u8, i64)>>,
}
impl Model {
    fn replay(log: &[Op]) -> Self {
        let mut m = Self::default();
        for &op in log {
            match op {
                Op::Add(x) => m.nodes.push(Some(x)),
                Op::Replace(i, x) => m.nodes[i] = Some(x),
                Op::Arc(u, v, k, w) => m.edges.push(Some((u, v, k, w))),
                Op::Weight(i, k, w) => {
                    let (u, v, _, _) = m.edges[i].unwrap();
                    m.edges[i] = Some((u, v, k, w));
                }
                Op::DropEdge(i) => m.edges[i] = None,
                Op::DropNode(i) => {
                    m.nodes[i] = None;
                    for edge in &mut m.edges {
                        if edge.is_some_and(|(u, v, _, _)| i == u || i == v) {
                            *edge = None;
                        }
                    }
                }
            }
        }
        m
    }
    fn live(&self) -> Vec<usize> {
        self.nodes
            .iter()
            .enumerate()
            .filter_map(|(i, x)| x.map(|_| i))
            .collect()
    }
    fn index(&self, graph: GraphId) -> BTreeMap<(NodeId, u8), usize> {
        let mut index = BTreeMap::new();
        for &(from, _, kind, _) in self.edges.iter().flatten() {
            *index
                .entry((NodeId::new(graph, from as u64), kind))
                .or_default() += 1;
        }
        index
    }
}
fn key(i: usize, value: i64) -> FeatureRef {
    FeatureRef {
        key: i as u64,
        version: value as u64,
    }
}

// A foreign backend: a flat, gapped vector and one prebuilt contiguous edge
// list per live node. No reads are charged to query time during preparation.
struct External {
    revision: Revision,
    rows: Vec<Option<(i64, Vec<Link<u8>>)>>,
}
impl External {
    fn build(revision: Revision, m: &Model) -> Self {
        let mut rows: Vec<_> = m.nodes.iter().map(|x| x.map(|v| (v, Vec::new()))).collect();
        let g = revision.graph();
        for (i, &e) in m.edges.iter().enumerate() {
            if let Some((u, v, kind, weight)) = e {
                rows[u].as_mut().unwrap().1.push(Link {
                    id: EdgeId::new(g, i as u64),
                    from: NodeId::new(g, u as u64),
                    to: NodeId::new(g, v as u64),
                    kind,
                    weight: weight as f64,
                });
            }
        }
        Self { revision, rows }
    }
    fn row(&self, id: NodeId) -> Result<&(i64, Vec<Link<u8>>), Error> {
        if id.graph() != self.revision.graph() {
            return Err(Error::ForeignGraph);
        }
        self.rows
            .get(id.number() as usize)
            .ok_or(Error::UnknownNode(id))?
            .as_ref()
            .ok_or(Error::DeletedNode(id))
    }
}
impl SearchGraph for External {
    type Kind = u8;
    fn revision(&self) -> Revision {
        self.revision
    }
    fn check(&self, id: NodeId) -> Result<(), Error> {
        self.row(id).map(|_| ())
    }
    fn feature(&self, id: NodeId) -> Result<FeatureRef, Error> {
        Ok(key(id.number() as usize, self.row(id)?.0))
    }
    fn raw_edges(
        &self,
        id: NodeId,
    ) -> Result<impl Iterator<Item = Result<Link<u8>, Error>> + '_, Error> {
        Ok(self.row(id)?.1.iter().copied().map(Ok))
    }
}
impl FeatureSource for External {
    type Feature = i64;
    fn revision(&self) -> Revision {
        self.revision
    }
    fn get(&self, id: NodeId, _: FeatureRef) -> Result<(FeatureRef, &i64), Error> {
        Ok((self.feature(id)?, &self.row(id)?.0))
    }
}
impl Reader for External {
    type Item = i64;
    fn revision(&self) -> Revision {
        self.revision
    }
    fn load(&self, id: NodeId) -> Result<&i64, Error> {
        Ok(&self.row(id)?.0)
    }
}

// Slow reference: inspect the event vectors, retain a linear queue and
// rescan the entire frontier at each selection. Rank by integer remainder.
fn oracle(
    m: &Model,
    r: Revision,
    start: NodeId,
    l: Limits,
    ranked: bool,
) -> (Vec<Step<u8>>, Work, Stop) {
    let mut work = Work::default();
    let mut result = Vec::new();
    if l.nodes == 0 {
        return (result, work, Stop::Nodes);
    }
    let mut pending = vec![Step {
        revision: r,
        node: start,
        parent: None,
        via: None,
        score: None,
        depth: 0,
    }];
    let mut seen = vec![start];
    let mut cutoff = None;
    let mut withheld = false;
    while !pending.is_empty() && result.len() < l.nodes {
        let mut best = 0;
        if ranked {
            for i in 1..pending.len() {
                let priority =
                    |j: usize| (pending[j].score.unwrap() as i64, pending[j].node.number());
                if priority(i) > priority(best) {
                    best = i;
                }
            }
        }
        let current = pending.remove(best);
        result.push(current);
        work.selected += 1;
        if result.len() == l.nodes {
            return (result, work, cutoff.unwrap_or(Stop::Nodes));
        }
        if current.depth >= l.depth {
            withheld = true;
            continue;
        }
        if cutoff.is_some() {
            continue;
        }
        if l.arcs == 0 {
            cutoff = Some(Stop::Arcs);
            continue;
        }
        if ranked && l.scores == 0 {
            cutoff = Some(Stop::Scores);
            continue;
        }
        work.expanded += 1;
        for (i, arc) in m.edges.iter().enumerate() {
            let Some((u, v, k, w)) = *arc else {
                continue;
            };
            if u as u64 != current.node.number() {
                continue;
            }
            work.raw_arcs += 1;
            let to = NodeId::new(r.graph(), v as u64);
            if k != 2 && !seen.contains(&to) {
                seen.push(to);
                let score = if ranked {
                    work.scored += 1;
                    work.feature_reads += 1;
                    Some((m.nodes[v].unwrap() % 5) as f64)
                } else {
                    None
                };
                pending.push(Step {
                    node: to,
                    revision: r,
                    parent: Some(current.node),
                    depth: current.depth + 1,
                    score,
                    via: Some(Link {
                        id: EdgeId::new(r.graph(), i as u64),
                        from: current.node,
                        to,
                        kind: k,
                        weight: w as f64,
                    }),
                });
            }
            if work.raw_arcs == l.arcs {
                cutoff = Some(Stop::Arcs);
                break;
            }
            if ranked && work.scored == l.scores {
                cutoff = Some(Stop::Scores);
                break;
            }
        }
    }
    (
        result,
        work,
        cutoff.unwrap_or(if withheld {
            Stop::Depth
        } else {
            Stop::Exhausted
        }),
    )
}

fn execute(
    g: &impl SearchGraph<Kind = u8>,
    external: &External,
    start: NodeId,
    l: Limits,
    ranked: bool,
) -> Selection<u8> {
    let s = Search::new(l).traced();
    if ranked {
        s.best_first(
            g,
            start,
            |e| e.kind != 2,
            external,
            |_, v| Ok((v % 5) as f64),
        )
        .unwrap()
    } else {
        s.bfs(g, start, |e| e.kind != 2).unwrap()
    }
}

fn verify(view: &Snapshot<i64, u8>, m: &Model, start: usize, limits: Limits) {
    let r = view.revision();
    let graph = r.graph();
    let external = External::build(r, m);
    let mut order = m
        .live()
        .into_iter()
        .map(|i| NodeId::new(graph, i as u64))
        .collect::<Vec<_>>();
    assert_eq!(view.nodes().collect::<Vec<_>>(), order);
    for &id in &order {
        let row = external.row(id).unwrap();
        assert_eq!(view.node(id).unwrap().value, row.0);
        assert_eq!(view.feature(id).unwrap(), external.feature(id).unwrap());
        assert_eq!(view.outgoing(id).unwrap().collect::<Vec<_>>(), row.1);
    }
    assert_eq!(view.edges().len(), m.edges.iter().flatten().count());
    order.reverse();
    let packed = view.pack_in(&order).unwrap();
    let origin = NodeId::new(graph, start as u64);
    for ranked in [false, true] {
        let expected = oracle(m, r, origin, limits, ranked);
        let got = execute(view, &external, origin, limits, ranked);
        assert_eq!(got.trace().unwrap(), expected.0);
        assert_eq!(
            got.ids(),
            expected.0.iter().map(|s| s.node).collect::<Vec<_>>()
        );
        assert_eq!((got.work(), got.stop()), (expected.1, expected.2));
        assert_eq!(got, execute(&external, &external, origin, limits, ranked));
        assert_eq!(got, execute(&packed, &external, origin, limits, ranked));
        let reading = got.read(&external).unwrap();
        assert_eq!(reading.selection().work().text_reads, expected.0.len());
    }
}

fn trial(seed: u64, log: &mut Vec<Op>) {
    let mut state = seed;
    let mut sample = |n: usize| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 32) as usize) % n
    };
    let mut journal = Journal::new().unwrap();
    let graph = journal.revision().graph();
    let node = |i: usize| NodeId::new(graph, i as u64);
    let edge = |i: usize| EdgeId::new(graph, i as u64);
    let mut index = BTreeMap::new();
    for step in 0..180 {
        let m = Model::replay(log);
        let live = m.live();
        let arcs: Vec<_> = m
            .edges
            .iter()
            .enumerate()
            .filter_map(|(i, e)| e.map(|_| i))
            .collect();
        let value = step + 1;
        let op = if live.len() < 4 {
            Op::Add(value)
        } else {
            let u = live[sample(live.len())];
            let v = live[sample(live.len())];
            let k = sample(3) as u8;
            match sample(12) {
                0 | 1 => Op::Add(value),
                2 => Op::Replace(u, value),
                3 => Op::DropNode(u),
                4 if !arcs.is_empty() => Op::DropEdge(arcs[sample(arcs.len())]),
                5 if !arcs.is_empty() => Op::Weight(arcs[sample(arcs.len())], k, value),
                _ => Op::Arc(u, v, k, value),
            }
        };
        let before = journal.revision();
        log.push(op);
        let (after, ()) = journal
            .commit(|tx| {
                match op {
                    Op::Add(x) => assert_eq!(
                        tx.insert(x, key(m.nodes.len(), x), -x)?,
                        node(m.nodes.len())
                    ),
                    Op::Replace(i, x) => tx.replace(node(i), x, key(i, x), -x)?,
                    Op::Arc(u, v, k, w) => assert_eq!(
                        tx.connect(node(u), node(v), k, w as f64)?,
                        edge(m.edges.len())
                    ),
                    Op::Weight(i, k, w) => tx.set_edge(edge(i), k, w as f64)?,
                    Op::DropEdge(i) => tx.remove_edge(edge(i))?,
                    Op::DropNode(i) => tx.remove_node(node(i), Incident::Cascade)?,
                }
                Ok(())
            })
            .unwrap();
        for change in journal.changes(before, after).unwrap()[0].changes() {
            if let Change::Edge { before, after } = change {
                if let Some(old) = before {
                    let count = index.get_mut(&(old.from, old.kind)).unwrap();
                    *count -= 1;
                    if *count == 0 {
                        index.remove(&(old.from, old.kind));
                    }
                }
                if let Some(new) = after {
                    *index.entry((new.from, new.kind)).or_insert(0usize) += 1;
                }
            }
        }
        let expected = Model::replay(log);
        assert_eq!(index, expected.index(graph));
        let live = expected.live();
        let start = live[sample(live.len())];
        let limits = Limits {
            nodes: sample(9),
            arcs: sample(13),
            scores: sample(10),
            depth: sample(5),
        };
        if step % 5 == 0 {
            let err = journal.commit(|tx| {
                tx.replace(node(start), -1, key(start, 0), i64::MIN)?;
                let _ignored = tx.connect(node(start), node(start), 0, f64::NAN);
                Ok(())
            });
            assert_eq!(err, Err(Error::InvalidWeight));
            assert_eq!(journal.revision(), after);
        }
        verify(journal.view(), &expected, start, limits);
        let prefix = 1 + sample(log.len());
        let past = Model::replay(&log[..prefix]);
        let old = journal.at(Revision::new(graph, prefix as u64)).unwrap();
        let choices = past.live();
        verify(&old, &past, choices[sample(choices.len())], limits);
    }
}

#[test]
fn edit_replay_incremental_index_and_two_search_policies_match_independent_oracles() {
    for seed in [11, 23, 31, 53, 71, 131, 197, 311] {
        let mut log = Vec::new();
        if let Err(panic) =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| trial(seed, &mut log)))
        {
            eprintln!("seed={seed} prefix={} ops={log:?}", log.len());
            std::panic::resume_unwind(panic);
        }
    }
}
