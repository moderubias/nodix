//! CPU smoke and scaling workloads. No wall-clock acceptance thresholds.
#![forbid(unsafe_code)]
mod support;
use nodix::memory::*;
use std::hint::black_box;
use std::time::Instant;
use support::*;

struct Case {
    shape: &'static str,
    n: usize,
    edges: usize,
    samples: usize,
    work: Work,
}
impl Case {
    fn summarize(&self, phase: &str, repeats: usize, mut ns: Vec<f64>) {
        ns.sort_unstable_by(f64::total_cmp);
        let last = ns.len() - 1;
        let w = self.work;
        println!(
            "{},{},{},{},{},{},{:.1},{:.1},{:.1},{},{},{},{},{}",
            self.shape,
            self.n,
            self.edges,
            phase,
            repeats,
            ns.len(),
            ns[last / 2],
            ns[last / 4],
            ns[3 * last / 4],
            w.selected,
            w.raw_arcs,
            w.scored,
            w.feature_reads,
            (self.n + 1) * std::mem::size_of::<usize>() + 4 * self.edges
        );
    }
    fn measure<T>(&self, phase: &str, repeats: usize, mut run: impl FnMut() -> T) {
        black_box(run());
        let mut times = Vec::new();
        for _ in 0..self.samples {
            let start = Instant::now();
            if repeats == 1 {
                let v = black_box(run());
                times.push(start.elapsed().as_secs_f64() * 1e9);
                drop(v);
            } else {
                for _ in 0..repeats {
                    black_box(run());
                }
                times.push(start.elapsed().as_secs_f64() * 1e9 / repeats as f64);
            }
        }
        self.summarize(phase, repeats, times);
    }
    fn edits(&self, f: &mut Fixture) {
        let rounds = 64;
        let mut samples: [Vec<f64>; 3] = std::array::from_fn(|_| Vec::new());
        for batch in 0..=self.samples {
            let mut keys = Vec::with_capacity(rounds);
            let timer = Instant::now();
            for j in 0..rounds {
                let (_, pair) = f
                    .history
                    .commit(|tx| {
                        let v = tx.insert(
                            j as u64,
                            FeatureRef {
                                key: j as u64,
                                version: 1,
                            },
                            0,
                        )?;
                        let e = tx.connect(v, f.start, 2, 1.)?;
                        Ok((v, e))
                    })
                    .unwrap();
                keys.push(pair);
            }
            let insert = timer.elapsed();
            let timer = Instant::now();
            for &(v, e) in &keys {
                f.history
                    .commit(|tx| {
                        tx.replace(
                            v,
                            99,
                            FeatureRef {
                                key: v.number(),
                                version: 2,
                            },
                            -5,
                        )?;
                        tx.set_edge(e, 3, 2.)
                    })
                    .unwrap();
            }
            let update = timer.elapsed();
            assert!(
                keys.iter()
                    .all(|&(v, e)| f.history.view().node(v).unwrap().value == 99
                        && f.history.view().edge(e).unwrap().weight == 2.)
            );
            let timer = Instant::now();
            for &(v, _) in &keys {
                f.history
                    .commit(|tx| tx.remove_node(v, Incident::Cascade))
                    .unwrap();
            }
            let delete = timer.elapsed();
            assert_eq!(f.history.view().nodes().len(), self.n);
            assert_eq!(f.history.view().edges().len(), self.edges);
            if batch != 0 {
                for (i, d) in [insert, update, delete].into_iter().enumerate() {
                    samples[i].push(d.as_secs_f64() * 1e9 / rounds as f64);
                }
            }
        }
        for (phase, times) in ["insert", "update", "delete"].into_iter().zip(samples) {
            self.summarize(phase, rounds, times);
        }
    }
}

fn run(shape: &'static str, n: usize, extended: bool) -> Work {
    let mut f = build(shape, n);
    let r = f.history.revision();
    let expected = select(f.history.view(), &f);
    f.history
        .commit(|tx| {
            tx.insert(
                0,
                FeatureRef {
                    key: u64::MAX,
                    version: 0,
                },
                -1,
            )
        })
        .unwrap();
    let old = f.history.at(r).unwrap();
    let p = old.pack().unwrap();
    let view = || {
        p.project(Direction::Directed, Loops::Keep, Merge::Sum, |_| true)
            .unwrap()
    };
    let projection = view();
    let op = projection.operator().unwrap();
    let x = projection.bind(4, &f.table).unwrap();

    // Validate the same prefix and values before collecting timed samples.
    assert_eq!(expected, select(&old, &f));
    assert_eq!(expected, select(&p, &f));
    let mut workspace = Search::new(LIMITS).workspace();
    let mut warm = || {
        workspace
            .best_first(&old, f.start, |_| true, &f.table, |_, x| Ok(x[0]))
            .unwrap()
    };
    assert_eq!(expected, warm());
    assert_eq!(expected.work().selected, LIMITS.nodes);
    assert!(expected.work().raw_arcs <= LIMITS.arcs && expected.work().scored <= LIMITS.scores);
    for id in old.nodes() {
        let a = old.outgoing(id).unwrap();
        let b = p.raw_edges(id).unwrap().map(Result::unwrap);
        assert!(a.eq(b));
    }
    let mut send = vec![0.; n * 4];
    let mut gather = vec![0.; n * 4];
    for e in old.edges() {
        let (u, v) = (e.from.number() as usize, e.to.number() as usize);
        for k in 0..4 {
            send[4 * v + k] += e.weight * f.table.features[u][k];
            gather[4 * u + k] += e.weight * f.table.features[v][k];
        }
    }
    assert_eq!(
        projection.send(&op, &x).unwrap().tensor().storage_slice(),
        send
    );
    assert_eq!(
        projection
            .gather_references(&op, &x)
            .unwrap()
            .tensor()
            .storage_slice(),
        gather
    );
    let work = expected.work();
    let case = Case {
        shape,
        n,
        edges: old.edges().len(),
        samples: if extended { 9 } else { 5 },
        work,
    };
    let small = if extended { 1000 } else { 100 };
    case.measure("neighbors32", small, || {
        old.outgoing(f.start)
            .unwrap()
            .take(32)
            .fold(0u64, |sum, e| sum ^ e.to.number())
    });
    case.measure("live_search", small, || select(black_box(&old), &f));
    case.measure("warm_search", small, &mut warm);
    case.measure("packed_search", small, || select(black_box(&p), &f));
    case.measure("read_selected", small, || {
        select(&old, &f).read(&old).unwrap()
    });
    case.measure("history", 1, || f.history.at(r).unwrap());
    case.measure("pack", 1, || old.pack().unwrap());
    case.measure("project", 1, view);
    case.measure("operator", 1, || projection.operator().unwrap());
    case.measure("bind", 1, || projection.bind(4, &f.table).unwrap());
    case.measure("send", 1, || projection.send(&op, &x).unwrap());
    case.measure("gather", 1, || {
        projection.gather_references(&op, &x).unwrap()
    });
    let last = f.history.view().nodes().last().unwrap();
    f.history
        .commit(|tx| tx.remove_node(last, Incident::Reject))
        .unwrap();
    case.edits(&mut f);
    work
}

fn main() {
    let extended = std::env::var_os("NODIX_EXTENDED").is_some();
    let sizes: &[usize] = if extended {
        &[512, 8192, 32768]
    } else {
        &[256, 2048]
    };
    println!(
        "shape,vertices,arcs,phase,repeats,samples,median_ns,q1_ns,q3_ns,query_selected,query_arcs,query_scores,query_features,csr_payload_bytes"
    );
    for shape in SHAPES {
        let mut baseline = None;
        for &n in sizes {
            let work = run(shape, n, extended);
            if let Some(first) = baseline {
                assert_eq!(work, first);
            }
            baseline = Some(work);
        }
    }
}
