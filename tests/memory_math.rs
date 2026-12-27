#![cfg(all(feature = "memory", feature = "csr", feature = "kernix"))]
use nodix::memory::*;

struct Source {
    rev: Revision,
    versions: Vec<u64>,
    rows: Vec<Vec<f64>>,
}
impl FeatureSource for Source {
    type Feature = [f64];
    fn revision(&self) -> Revision {
        self.rev
    }
    fn get(&self, _: NodeId, reference: FeatureRef) -> Result<(FeatureRef, &[f64]), Error> {
        let i = reference.key as usize;
        let row = self.rows.get(i).ok_or(Error::Provider("absent"))?;
        Ok((
            FeatureRef {
                key: reference.key,
                version: self.versions[i],
            },
            row,
        ))
    }
}
fn graph(n: usize, arcs: &[(usize, usize, u8, f64)]) -> (Journal<(), u8>, Vec<NodeId>) {
    let mut g = Journal::new().unwrap();
    let (_, ids) = g
        .commit(|tx| {
            let ids = (0..n)
                .map(|i| {
                    tx.insert(
                        (),
                        FeatureRef {
                            key: i as u64,
                            version: 1,
                        },
                        0,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            for &(u, v, k, w) in arcs {
                tx.connect(ids[u], ids[v], k, w)?;
            }
            Ok(ids)
        })
        .unwrap();
    (g, ids)
}
fn project(p: &Packed<(), u8>) -> Projection<'_, (), u8> {
    p.project(Direction::Directed, Loops::Keep, Merge::Sum, |_| true)
        .unwrap()
}

#[test]
fn send_and_gather_have_distinct_causal_directions() {
    let (g, _) = graph(3, &[(2, 1, 1, 1.), (1, 0, 1, 1.)]);
    let p = g.view().pack().unwrap();
    let view = project(&p);
    let op = view.operator().unwrap();
    let src = Source {
        rev: g.revision(),
        versions: vec![1; 3],
        rows: vec![vec![1.], vec![10.], vec![100.]],
    };
    let x = view.bind(1, &src).unwrap();
    assert_eq!(
        view.send(&op, &x).unwrap().tensor().storage_slice(),
        [10., 100., 0.]
    );
    assert_eq!(
        view.gather_references(&op, &x)
            .unwrap()
            .tensor()
            .storage_slice(),
        [0., 1., 10.]
    );
}

#[test]
fn weighted_projections_match_independent_arc_sums_across_channels() {
    let arcs = [
        (2, 1, 0, 0.5),
        (0, 0, 1, 2.),
        (2, 1, 1, -1.),
        (1, 0, 0, 4.),
        (2, 1, 0, 0.25),
    ];
    let (g, ids) = graph(4, &arcs);
    let order = [3, 1, 2, 0];
    let packed = g.view().pack_in(&order.map(|i| ids[i])).unwrap();
    let source = Source {
        rev: g.revision(),
        versions: vec![1; 4],
        rows: vec![vec![2., 3.], vec![7., 11.], vec![13., 17.], vec![19., 23.]],
    };
    for kind in [None, Some(0), Some(1)] {
        let v = packed
            .project(Direction::Directed, Loops::Keep, Merge::Sum, |e| {
                kind.is_none_or(|k| k == e.kind)
            })
            .unwrap();
        let op = v.operator().unwrap();
        let x = v.bind(2, &source).unwrap();
        let mut sent = [0.; 8];
        let mut gathered = [0.; 8];
        for &(u, w, k, weight) in &arcs {
            if kind.is_some_and(|t| k != t) {
                continue;
            }
            for channel in 0..2 {
                let pos = |n| order.iter().position(|&i| i == n).unwrap() * 2 + channel;
                sent[pos(w)] += source.rows[u][channel] * weight;
                gathered[pos(u)] += source.rows[w][channel] * weight;
            }
        }
        assert_eq!(v.send(&op, &x).unwrap().tensor().storage_slice(), sent);
        assert_eq!(
            v.gather_references(&op, &x)
                .unwrap()
                .tensor()
                .storage_slice(),
            gathered
        );
    }
}

#[test]
fn reject_stale_operators_features_and_external_versions() {
    let (mut g, ids) = graph(3, &[(2, 1, 1, 1.), (1, 0, 2, 1.)]);
    let rev = g.revision();
    let p = g.view().pack().unwrap();
    let v = project(&p);
    let mut src = Source {
        rev,
        versions: vec![1; 3],
        rows: vec![vec![1.], vec![10.], vec![100.]],
    };
    let x = v.bind(1, &src).unwrap();
    let op = v.operator().unwrap();
    let partial = p
        .project(Direction::Directed, Loops::Keep, Merge::Sum, |e| {
            e.kind == 1
        })
        .unwrap();
    assert!(matches!(
        partial.send(&op, &x),
        Err(BindingError::Graph(Error::WrongLayout))
    ));
    let op2 = partial.operator().unwrap();
    assert!(matches!(
        partial.send(&op2, &x),
        Err(BindingError::Graph(Error::WrongLayout))
    ));
    let repacked = g.view().pack().unwrap();
    assert!(matches!(
        project(&repacked).send(&op, &x),
        Err(BindingError::Graph(Error::WrongLayout))
    ));
    let reverse = g.view().pack_in(&[ids[2], ids[1], ids[0]]).unwrap();
    assert!(matches!(
        project(&reverse).gather_references(&op, &x),
        Err(BindingError::Graph(Error::WrongLayout))
    ));
    let (other, _) = graph(3, &[(2, 1, 1, 1.), (1, 0, 2, 1.)]);
    assert!(matches!(
        project(&other.view().pack().unwrap()).send(&op, &x),
        Err(BindingError::Graph(Error::WrongLayout))
    ));
    let edge = g.view().edges().next().unwrap();
    g.commit(|tx| tx.set_edge(edge.id, edge.kind, 4.)).unwrap();
    let new = g.view().pack().unwrap();
    assert!(matches!(
        project(&new).send(&op, &x),
        Err(BindingError::Graph(Error::WrongLayout))
    ));
    assert!(matches!(
        project(&new).bind(1, &src),
        Err(BindingError::Graph(Error::WrongRevision))
    ));
    src.versions[0] = 2;
    assert!(matches!(
        v.bind(1, &src),
        Err(BindingError::Graph(Error::WrongFeature(_)))
    ));
    src.versions[0] = 1;
    assert!(matches!(
        v.bind(2, &src),
        Err(BindingError::Graph(Error::Shape))
    ));
    src.rows[0][0] = f64::NAN;
    assert!(matches!(
        v.bind(1, &src),
        Err(BindingError::Graph(Error::NonFinite))
    ));
    assert_eq!(
        v.send(&op, &x).unwrap().tensor().storage_slice(),
        [10., 100., 0.]
    );
}

#[test]
fn feature_only_replacement_invalidates_aligned_rows_and_replay_stays_usable() {
    let (mut g, ids) = graph(2, &[(1, 0, 0, 1.)]);
    let first = g.revision();
    let old_source = Source {
        rev: first,
        versions: vec![1, 1],
        rows: vec![vec![2.], vec![8.]],
    };
    let prior = g.view().pack().unwrap();
    let left = project(&prior);
    let op = left.operator().unwrap();
    let x = left.bind(1, &old_source).unwrap();
    let (latest, ()) = g
        .commit(|tx| tx.replace(ids[0], (), FeatureRef { key: 0, version: 2 }, -10))
        .unwrap();
    let source = Source {
        rev: latest,
        versions: vec![2, 1],
        rows: vec![vec![3.], vec![8.]],
    };
    let p = g.view().pack().unwrap();
    let right = project(&p);
    assert!(matches!(
        right.gather_references(&op, &x),
        Err(BindingError::Graph(Error::WrongLayout))
    ));
    let next = right.operator().unwrap();
    assert!(matches!(
        right.send(&next, &x),
        Err(BindingError::Graph(Error::WrongLayout))
    ));
    let got = right
        .gather_references(&next, &right.bind(1, &source).unwrap())
        .unwrap();
    assert_eq!(got.tensor().storage_slice(), [0., 3.]);
    let replay = g.at(first).unwrap().pack().unwrap();
    let old = project(&replay);
    let back = old
        .gather_references(&old.operator().unwrap(), &old.bind(1, &old_source).unwrap())
        .unwrap();
    assert_eq!(back.tensor().storage_slice(), [0., 2.]);
    let undirected = prior
        .project(Direction::Undirected, Loops::Drop, Merge::Reject, |_| true)
        .unwrap();
    assert!(matches!(
        undirected.operator(),
        Err(BindingError::Graph(Error::WrongDirection))
    ));
}

#[test]
fn finite_parallel_terms_must_also_have_a_finite_sum() {
    let (g, _) = graph(2, &[(0, 1, 1, f64::MAX), (0, 1, 1, f64::MAX)]);
    assert!(matches!(
        g.view()
            .pack()
            .unwrap()
            .project(Direction::Directed, Loops::Keep, Merge::Sum, |_| true),
        Err(Error::NonFinite)
    ));
}
