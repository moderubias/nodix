#![cfg(feature = "memory")]
use nodix::memory::*;
use std::cell::Cell;

struct Star {
    revision: Revision,
    rows: Cell<usize>,
    pulls: Cell<usize>,
    gets: Cell<usize>,
    checks: Cell<usize>,
}
impl Star {
    fn new() -> Self {
        Self {
            revision: Revision::new(GraphId::fresh().unwrap(), 1),
            rows: Cell::new(0),
            pulls: Cell::new(0),
            gets: Cell::new(0),
            checks: Cell::new(0),
        }
    }
    fn id(&self, n: u64) -> NodeId {
        NodeId::new(self.revision.graph(), n)
    }
}
impl SearchGraph for Star {
    type Kind = u8;
    fn revision(&self) -> Revision {
        self.revision
    }
    fn check(&self, id: NodeId) -> Result<(), Error> {
        self.checks.set(self.checks.get() + 1);
        if id.number() > 1_000_000 {
            return Err(Error::UnknownNode(id));
        }
        Ok(())
    }
    fn feature(&self, id: NodeId) -> Result<FeatureRef, Error> {
        Ok(FeatureRef {
            key: id.number(),
            version: 1,
        })
    }
    fn raw_edges(
        &self,
        id: NodeId,
    ) -> Result<impl Iterator<Item = Result<Link<u8>, Error>>, Error> {
        self.rows.set(self.rows.get() + 1);
        let end = if id.number() == 0 { 1_000_000 } else { 0 };
        Ok((1..=end).map(move |i| {
            self.pulls.set(self.pulls.get() + 1);
            Ok(Link {
                id: EdgeId::new(self.revision.graph(), i),
                from: id,
                to: self.id(i),
                kind: 0,
                weight: 1.,
            })
        }))
    }
}
impl FeatureSource for Star {
    type Feature = ();
    fn revision(&self) -> Revision {
        self.revision
    }
    fn get(&self, _id: NodeId, key: FeatureRef) -> Result<(FeatureRef, &()), Error> {
        self.gets.set(self.gets.get() + 1);
        Ok((key, &()))
    }
}

fn search(b: usize, a: usize, s: usize, h: usize) -> Search {
    Search::new(Limits {
        nodes: b,
        arcs: a,
        scores: s,
        depth: h,
    })
}

#[test]
fn million_vertex_star_never_reads_one_more_edge() {
    let g = Star::new();
    let calls = Cell::new(0);
    let score = |_: NodeId, _: &()| {
        calls.set(calls.get() + 1);
        Ok(0.)
    };
    let zero = search(0, 20, 20, 3)
        .best_first(&g, g.id(0), |_| true, &g, score)
        .unwrap();
    assert_eq!(zero.work(), Work::default());
    assert_eq!(g.checks.get(), 0);
    for (q, stop) in [
        (search(1, 20, 20, 5), Stop::Nodes),
        (search(5, 20, 20, 0), Stop::Depth),
        (search(5, 0, 20, 4), Stop::Arcs),
        (search(5, 20, 0, 4), Stop::Scores),
    ] {
        let r = q.best_first(&g, g.id(0), |_| true, &g, score).unwrap();
        assert_eq!(r.stop(), stop);
        assert_eq!(r.ids(), [g.id(0)]);
        assert!(r.trace().is_none());
    }
    assert_eq!(
        (g.rows.get(), g.pulls.get(), g.gets.get(), calls.get()),
        (0, 0, 0, 0)
    );
    let r = search(5, 3, 20, 5)
        .best_first(&g, g.id(0), |_| false, &g, score)
        .unwrap();
    assert_eq!(r.work().raw_arcs, 3);
    assert_eq!(r.ids(), [g.id(0)]);
    assert_eq!(r.stop(), Stop::Arcs);
    assert_eq!(
        (g.rows.get(), g.pulls.get(), g.gets.get(), calls.get()),
        (1, 3, 0, 0)
    );
    let r = search(4, 20, 2, 4)
        .best_first(&g, g.id(0), |_| true, &g, score)
        .unwrap();
    assert_eq!(r.ids(), [g.id(0), g.id(2), g.id(1)]);
    assert_eq!(r.stop(), Stop::Scores);
    assert_eq!(
        (g.rows.get(), g.pulls.get(), g.gets.get(), calls.get()),
        (2, 5, 2, 2)
    );
    let b = search(2, 3, 0, 2).bfs(&g, g.id(0), |_| true).unwrap();
    assert_eq!(b.ids(), [g.id(0), g.id(1)]);
    assert_eq!(b.stop(), Stop::Arcs);
    assert_eq!(
        (g.rows.get(), g.pulls.get(), g.gets.get(), calls.get()),
        (3, 8, 2, 2)
    );
}

struct Scores {
    revision: Revision,
    version: u64,
    values: Vec<f64>,
}
impl FeatureSource for Scores {
    type Feature = f64;
    fn revision(&self) -> Revision {
        self.revision
    }
    fn get(&self, _: NodeId, k: FeatureRef) -> Result<(FeatureRef, &f64), Error> {
        let value = self
            .values
            .get(k.key as usize)
            .ok_or(Error::Provider("feature missing"))?;
        Ok((
            FeatureRef {
                version: self.version,
                ..k
            },
            value,
        ))
    }
}
#[test]
fn shared_frontier_filters_dedup_ties_and_trace_are_explicit() {
    let mut g = Journal::new().unwrap();
    let (rev, ids) = g
        .commit(|tx| {
            let ids = (0..6)
                .map(|key| tx.insert(key, FeatureRef { key, version: 1 }, 0))
                .collect::<Result<Vec<_>, _>>()?;
            for (u, v, k) in [
                (0, 0, 0),
                (0, 1, 1),
                (0, 1, 2),
                (0, 2, 0),
                (0, 4, 9),
                (2, 0, 0),
                (2, 3, 0),
                (2, 1, 0),
                (3, 5, 0),
                (1, 5, 0),
            ] {
                tx.connect(ids[u], ids[v], k, 1.)?;
            }
            Ok(ids)
        })
        .unwrap();
    let s = Scores {
        revision: rev,
        version: 1,
        values: vec![0., 2., 3., 1., 0., 5.],
    };
    let q = search(4, 100, 100, 3).traced();
    let r = q
        .best_first(g.view(), ids[0], |e| e.kind != 9, &s, |_, v| Ok(*v))
        .unwrap();
    assert_eq!(r.ids(), [ids[0], ids[2], ids[1], ids[5]]);
    assert_eq!(r.stop(), Stop::Nodes);
    assert_eq!(
        r.work(),
        Work {
            selected: 4,
            expanded: 3,
            raw_arcs: 9,
            scored: 4,
            feature_reads: 4,
            text_reads: 0
        }
    );
    let trace = r.trace().unwrap();
    assert_eq!(trace[0].via, None);
    assert_eq!(trace[1].score, Some(3.));
    assert_eq!(trace[2].parent, Some(ids[0]));
    assert_eq!(trace[2].via.unwrap().kind, 1);
    assert_eq!(trace[2].via.unwrap().id.number(), 1);
    assert_eq!(trace[3].depth, 2);
    assert_eq!(trace[3].revision, rev);
    let read = r.read(g.view()).unwrap();
    assert_eq!(
        read.items().iter().map(|x| **x).collect::<Vec<_>>(),
        [0, 2, 1, 5]
    );
    assert_eq!(read.selection().work().text_reads, 4);
    let fifo = search(20, 100, 0, 1)
        .bfs(g.view(), ids[0], |e| e.kind != 9)
        .unwrap();
    assert_eq!(fifo.ids(), [ids[0], ids[1], ids[2]]);
    assert_eq!(fifo.stop(), Stop::Depth);
    assert_eq!(fifo.work().raw_arcs, 5);
    assert_eq!(fifo.work().scored, 0);
    let r = search(20, 100, 0, 10)
        .bfs(g.view(), ids[0], |_| true)
        .unwrap();
    assert_eq!(r.stop(), Stop::Exhausted);
    assert_eq!(r.work().raw_arcs, 10);
    assert_eq!(r.ids().len(), 6);
}

#[test]
fn source_and_score_errors_are_not_silent() {
    let mut g = Journal::new().unwrap();
    let empty = g.revision();
    let zero = NodeId::new(empty.graph(), 0);
    let q = search(2, 5, 5, 1);
    assert_eq!(
        q.bfs(g.view(), zero, |_| true).unwrap_err(),
        Error::UnknownNode(zero)
    );
    let (rev, b) = g
        .commit(|tx| {
            let a = tx.insert((), FeatureRef { key: 0, version: 1 }, 0)?;
            let b = tx.insert((), FeatureRef { key: 1, version: 1 }, 0)?;
            tx.connect(a, b, (), 1.)?;
            Ok(b)
        })
        .unwrap();
    let mut s = Scores {
        revision: empty,
        version: 1,
        values: vec![],
    };
    let query = |s: &Scores| q.best_first(g.view(), zero, |_| true, s, |_, v| Ok(*v));
    assert_eq!(query(&s).unwrap_err(), Error::WrongRevision);
    s.revision = rev;
    assert_eq!(query(&s).unwrap_err(), Error::Provider("feature missing"));
    s.values = vec![0., 1.];
    s.version = 2;
    assert_eq!(query(&s).unwrap_err(), Error::WrongFeature(b));
    s.version = 1;
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        s.values[1] = invalid;
        assert_eq!(query(&s).unwrap_err(), Error::InvalidScore(b));
    }
    let missing = NodeId::new(rev.graph(), 5);
    assert_eq!(
        q.bfs(g.view(), missing, |_| true).unwrap_err(),
        Error::UnknownNode(missing)
    );
}

#[test]
fn best_first_never_reparents_an_earlier_deeper_discovery() {
    let mut g = Journal::new().unwrap();
    let (rev, ids) = g
        .commit(|tx| {
            let ids = (0..6)
                .map(|key| tx.insert(key, FeatureRef { key, version: 1 }, 0))
                .collect::<Result<Vec<_>, _>>()?;
            for (u, v) in [(0, 1), (0, 2), (1, 3), (3, 4), (2, 4), (4, 5)] {
                tx.connect(ids[u], ids[v], (), 1.)?;
            }
            Ok(ids)
        })
        .unwrap();
    let source = Scores {
        revision: rev,
        version: 1,
        values: vec![0., 6., 3., 5., 1., 0.],
    };
    let q = search(6, 20, 20, 3).traced();
    let r = q
        .best_first(g.view(), ids[0], |_| true, &source, |_, v| Ok(*v))
        .unwrap();
    assert_eq!(r.ids(), [ids[0], ids[1], ids[3], ids[2], ids[4]]);
    let last = r.trace().unwrap().last().unwrap();
    assert_eq!((last.parent, last.depth), (Some(ids[3]), 3));
    assert_eq!(r.stop(), Stop::Depth);
    assert_eq!(r.work().scored, 4);
    let bfs = q.bfs(g.view(), ids[0], |_| true).unwrap();
    assert!(bfs.ids().contains(&ids[5]));
}

#[test]
fn final_selection_does_not_open_another_row_or_call_a_failed_provider() {
    let g = Star::new();
    let q = search(2, 10, 10, 4);
    let fail = q.best_first(
        &g,
        g.id(0),
        |_| true,
        &g,
        |_, _| Err(Error::Provider("score")),
    );
    assert_eq!(fail.unwrap_err(), Error::Provider("score"));
    assert_eq!((g.rows.get(), g.pulls.get(), g.gets.get()), (1, 1, 1));
}

#[test]
fn reused_frontier_cannot_leak_across_errors_or_graphs() {
    let a = Star::new();
    let b = Star::new();
    let q = search(2, 8, 7, 3).traced();
    let mut buffer = q.workspace();
    let first = buffer
        .best_first(&a, a.id(0), |_| true, &a, |id, _| Ok(id.number() as f64))
        .unwrap();
    assert_eq!(first.ids(), [a.id(0), a.id(7)]);
    assert!(matches!(
        buffer.best_first(
            &b,
            b.id(0),
            |_| true,
            &b,
            |id, _| if id.number() == 3 {
                Err(Error::Provider("interrupted"))
            } else {
                Ok(0.)
            }
        ),
        Err(Error::Provider("interrupted"))
    ));
    let after = buffer.bfs(&a, a.id(1), |_| true).unwrap();
    assert_eq!(after.stop(), Stop::Exhausted);
    assert_eq!(after.ids(), [a.id(1)]);
    assert_eq!(
        buffer.bfs(&b, b.id(0), |_| true),
        q.bfs(&b, b.id(0), |_| true)
    );
    assert_eq!(
        buffer.best_first(&a, a.id(0), |_| true, &a, |_, _| Ok(0.)),
        q.best_first(&a, a.id(0), |_| true, &a, |_, _| Ok(0.))
    );
}

struct Fallible {
    rev: Revision,
    rows: Cell<usize>,
    pulls: Cell<usize>,
    arc: Link<u8>,
}
impl SearchGraph for Fallible {
    type Kind = u8;
    fn revision(&self) -> Revision {
        self.rev
    }
    fn check(&self, id: NodeId) -> Result<(), Error> {
        if id.number() <= 1 {
            Ok(())
        } else {
            Err(Error::UnknownNode(id))
        }
    }
    fn feature(&self, _: NodeId) -> Result<FeatureRef, Error> {
        Err(Error::Provider("not indexed"))
    }
    fn raw_edges(
        &self,
        id: NodeId,
    ) -> Result<impl Iterator<Item = Result<Link<u8>, Error>> + '_, Error> {
        self.rows.set(self.rows.get() + 1);
        if id.number() == 1 {
            return Err(Error::Provider("row missing"));
        }
        Ok([Ok(self.arc), Err(Error::Provider("stream failed"))]
            .into_iter()
            .inspect(|_| self.pulls.set(self.pulls.get() + 1)))
    }
}

#[test]
fn raw_limit_avoids_even_an_error_probe_and_reports_source_failures() {
    let graph = GraphId::fresh().unwrap();
    let (a, b) = (NodeId::new(graph, 0), NodeId::new(graph, 1));
    let mut g = Fallible {
        rev: Revision::new(graph, 1),
        rows: Cell::new(0),
        pulls: Cell::new(0),
        arc: Link {
            id: EdgeId::new(graph, 0),
            from: a,
            to: b,
            kind: 0,
            weight: 1.,
        },
    };
    let limit = search(2, 1, 1, 2);
    let r = limit.bfs(&g, a, |_| true).unwrap();
    assert_eq!(r.ids(), [a, b]);
    assert_eq!(r.stop(), Stop::Arcs);
    assert_eq!((g.rows.get(), g.pulls.get()), (1, 1));
    assert_eq!(
        search(2, 2, 0, 2).bfs(&g, a, |_| true).unwrap_err(),
        Error::Provider("stream failed")
    );
    assert_eq!(
        limit.bfs(&g, b, |_| true).unwrap_err(),
        Error::Provider("row missing")
    );
    g.arc.weight = f64::INFINITY;
    assert_eq!(
        limit.bfs(&g, a, |_| false).unwrap_err(),
        Error::InvalidWeight
    );
    g.arc.weight = 1.;
    g.arc.from = b;
    assert_eq!(
        limit.bfs(&g, a, |_| true).unwrap_err(),
        Error::InvalidArc(g.arc.id)
    );
    g.arc.from = a;
    g.arc.to = NodeId::new(GraphId::fresh().unwrap(), 0);
    assert_eq!(
        limit.bfs(&g, a, |_| true).unwrap_err(),
        Error::InvalidArc(g.arc.id)
    );
}
