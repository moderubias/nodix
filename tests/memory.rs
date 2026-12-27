#![cfg(feature = "memory")]
use nodix::core::Neighbors;
use nodix::memory::*;
use std::sync::Arc;

fn feature(key: u64) -> FeatureRef {
    FeatureRef { key, version: 1 }
}

#[test]
fn failed_tail_rolls_back_incident_changes_and_never_reuses_handles() {
    let mut g = Journal::<String, u8>::new().unwrap();
    let (r, (a, b, ab)) = g
        .commit(|tx| {
            let a = tx.insert("a".into(), feature(0), 100)?;
            let b = tx.insert("b".into(), feature(1), 5)?;
            let ab = tx.connect(a, b, 1, 1.)?;
            tx.connect(a, b, 2, -1.)?;
            tx.connect(b, b, 3, 2.)?;
            Ok((a, b, ab))
        })
        .unwrap();
    let mut leaked = None;
    let mut lost_edge = None;
    let err = g
        .commit(|tx| {
            tx.set_edge(ab, 4, 0.5)?;
            tx.replace(a, "edited".into(), feature(9), 0)?;
            tx.remove_node(b, Incident::Cascade)?;
            let c = tx.insert("c".into(), feature(2), 99)?;
            leaked = Some(c);
            lost_edge = Some(tx.connect(a, c, 2, 1.)?);
            tx.connect(a, b, 1, 0.)
        })
        .unwrap_err();
    assert_eq!(err, Error::DeletedNode(b));
    assert_eq!(g.revision(), r);
    assert_eq!(g.changes(r, r).unwrap().len(), 0);
    assert_eq!(g.view().node(a).unwrap().value, "a");
    assert_eq!(g.view().edge(ab).unwrap().kind, 1);
    assert!(g.view().neighbors(a).eq([b, b]));
    assert!(g.view().neighbors(b).eq([b]));
    let (_, (c, e)) = g
        .commit(|tx| {
            let c = tx.insert("c".into(), feature(2), 100)?;
            Ok((c, tx.connect(a, c, 2, 1.)?))
        })
        .unwrap();
    assert_ne!(leaked, Some(c));
    assert_ne!(lost_edge, Some(e));
    assert!(matches!(
        g.view().node(leaked.unwrap()),
        Err(Error::UnknownNode(_))
    ));
    assert!(matches!(
        g.view().edge(lost_edge.unwrap()),
        Err(Error::UnknownEdge(_))
    ));
}

#[test]
fn history_keeps_shared_nonclone_payloads_weights_and_isolates() {
    struct Blob([u8; 32]);
    let mut g = Journal::<Arc<Blob>, u8>::new().unwrap();
    let data = Arc::new(Blob([7; 32]));
    let (r, (a, b, e)) = g
        .commit(|tx| {
            let a = tx.insert(data.clone(), feature(0), 100)?;
            let b = tx.insert(data.clone(), feature(1), 5)?;
            Ok((a, b, tx.connect(b, a, 3, 2.)?))
        })
        .unwrap();
    assert!(matches!(
        g.commit(|tx| tx.remove_node(a, Incident::Reject)),
        Err(Error::HasEdges(_))
    ));
    let (r2, ()) = g
        .commit(|tx| {
            tx.replace(
                b,
                Arc::new(Blob([9; 32])),
                FeatureRef { key: 1, version: 2 },
                -5,
            )?;
            tx.set_edge(e, 1, 4.)?;
            tx.remove_node(a, Incident::Cascade)
        })
        .unwrap();
    let old = g.at(r).unwrap();
    assert!(Arc::ptr_eq(&old.node(b).unwrap().value, &data));
    assert_eq!(old.node(b).unwrap().value.0[0], 7);
    assert_eq!(old.node(b).unwrap().feature, feature(1));
    assert_eq!(old.edge(e).unwrap().weight, 2.);
    assert_eq!(g.view().node(b).unwrap().value.0[0], 9);
    assert_eq!(g.view().node(b).unwrap().event_time, -5);
    assert_eq!(g.view().nodes().collect::<Vec<_>>(), [b]);
    assert!(matches!(g.view().edge(e), Err(Error::DeletedEdge(_))));
    assert_eq!(g.changes(r, r2).unwrap()[0].changes().len(), 4);
    assert!(g.changes(r2, r).is_err());
    assert!(g.at(Revision::new(r.graph(), r2.number() + 1)).is_err());
    let other = Journal::<(), ()>::new().unwrap();
    assert!(g.at(other.revision()).is_err());
    assert!(other.view().node(b).is_err());
    assert!(other.view().edge(e).is_err());
}

#[test]
fn unwind_poison_and_empty_edits_preserve_the_boundary() {
    let mut g = Journal::<(), ()>::new().unwrap();
    let r = g.revision();
    assert_eq!(g.commit(|_| Ok(())), Err(Error::EmptyBatch));
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = g.commit::<()>(|tx| {
            tx.insert((), feature(1), 0)?;
            panic!("abort edit");
        });
    }));
    assert!(failure.is_err());
    assert_eq!(g.revision(), r);
    assert_eq!(g.view().nodes().len(), 0);
    let (_, id) = g.commit(|tx| tx.insert((), feature(1), 1)).unwrap();
    let mut other = Journal::<(), ()>::new().unwrap();
    let (_, foreign) = other.commit(|tx| tx.insert((), feature(1), 0)).unwrap();
    assert_eq!(
        g.commit(|tx| tx.connect(id, foreign, (), 1.)),
        Err(Error::ForeignGraph)
    );
    assert_eq!(
        g.commit(|tx| tx.connect(id, id, (), f64::INFINITY)),
        Err(Error::InvalidWeight)
    );
}
