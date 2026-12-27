#![cfg(all(feature = "memory", feature = "csr"))]
use nodix::memory::*;

struct Archive {
    revision: Revision,
    rows: Vec<(FeatureRef, i64)>,
}
impl FeatureSource for Archive {
    type Feature = i64;
    fn revision(&self) -> Revision {
        self.revision
    }
    fn get(&self, _: NodeId, address: FeatureRef) -> Result<(FeatureRef, &i64), Error> {
        let (key, value) = self
            .rows
            .get(address.key as usize)
            .ok_or(Error::Provider("historical feature unavailable"))?;
        Ok((*key, value))
    }
}
fn address(key: u64) -> FeatureRef {
    FeatureRef { key, version: 1 }
}
fn query(
    graph: &impl SearchGraph<Kind = u8>,
    start: NodeId,
    source: &Archive,
) -> Result<Selection<u8>, Error> {
    Search::new(Limits {
        nodes: 2,
        arcs: 16,
        scores: 16,
        depth: 3,
    })
    .traced()
    .best_first(
        graph,
        start,
        |e| e.weight >= 0.5,
        source,
        |_, v| Ok(-((99 - *v).abs() as f64)),
    )
}

#[test]
fn old_search_and_read_are_invariant_to_adversarial_suffix() {
    let mut g = Journal::new().unwrap();
    let (r, (a, b, c, start, edge)) = g
        .commit(|tx| {
            let a = tx.insert("baseline", address(0), 100)?;
            let b = tx.insert("preferred", address(1), 200)?;
            let c = tx.insert("secondary", address(2), 300)?;
            let start = tx.insert("start", address(3), 400)?;
            tx.connect(start, c, 1, 1.)?;
            let e = tx.connect(start, b, 2, 1.)?;
            tx.connect(c, a, 1, 1.)?;
            Ok((a, b, c, start, e))
        })
        .unwrap();
    let old = Archive {
        revision: r,
        rows: vec![
            (address(0), 10),
            (address(1), 95),
            (address(2), 80),
            (address(3), 0),
        ],
    };
    let expected = query(g.view(), start, &old).unwrap();
    assert_eq!(expected.ids(), [start, b]);
    let initial = g.view().pack().unwrap();
    let (now, answer) = g
        .commit(|tx| {
            let answer = tx.insert("exact future answer", address(4), 500)?;
            let near = tx.insert("more similar", address(5), 600)?;
            let late = tx.insert("late event", address(6), -10_000)?;
            tx.connect(start, near, 2, 0.75)?;
            tx.connect(start, late, 3, 1.)?;
            tx.connect(start, answer, 4, 1.)?;
            tx.set_edge(edge, 9, 0.25)?;
            tx.replace(b, "new payload", FeatureRef { key: 1, version: 2 }, -5)?;
            tx.remove_node(c, Incident::Cascade)?;
            Ok(answer)
        })
        .unwrap();
    let latest = Archive {
        revision: now,
        rows: vec![
            (address(0), 10),
            (FeatureRef { key: 1, version: 2 }, 11),
            (address(2), 80),
            (address(3), 0),
            (address(4), 99),
            (address(5), 98),
            (address(6), 90),
        ],
    };
    let replay = g.at(r).unwrap();
    assert_eq!(replay.node(b).unwrap().value, "preferred");
    assert_eq!(replay.node(b).unwrap().feature, address(1));
    assert_eq!(replay.edge(edge).unwrap().weight, 1.);
    assert_eq!(query(&replay, start, &old).unwrap(), expected);
    assert_eq!(query(&initial, start, &old).unwrap(), expected);
    let reversed = replay.pack_in(&[start, c, b, a]).unwrap();
    assert_eq!(query(&reversed, start, &old).unwrap(), expected);
    assert_eq!(query(&replay, start, &latest), Err(Error::WrongRevision));
    assert_eq!(query(g.view(), start, &old), Err(Error::WrongRevision));
    assert_eq!(
        query(
            &replay,
            start,
            &Archive {
                revision: r,
                rows: vec![]
            }
        ),
        Err(Error::Provider("historical feature unavailable"))
    );
    assert_eq!(
        query(&replay, start, &old)
            .unwrap()
            .read(g.view())
            .unwrap_err(),
        Error::WrongRevision
    );
    let prior = expected.read(&replay).unwrap();
    let again = query(&reversed, start, &old)
        .unwrap()
        .read(&reversed)
        .unwrap();
    assert_eq!(prior.selection(), again.selection());
    assert_eq!(prior.items(), again.items());
    let control = query(g.view(), start, &latest)
        .unwrap()
        .read(g.view())
        .unwrap();
    assert_eq!(control.selection().ids(), [start, answer]);
    assert_eq!(control.items()[1], &"exact future answer");
    assert_ne!(prior.items(), control.items());
    assert_eq!(
        prior.selection().work().text_reads,
        control.selection().work().text_reads
    );
}
