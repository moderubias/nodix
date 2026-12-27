//! Run with cargo bench --bench compare. Preparation and equivalence checks are untimed.
use graph_builder::prelude::{CsrLayout, DirectedCsrGraph, DirectedNeighbors, GraphBuilder};
use nodix::prelude::*;
#[path = "support/marks.rs"]
mod marks;
use petgraph::csr::Csr;
use std::hint::black_box;
use std::time::Instant;

type Edge = (u32, u32);
type PetCsr = Csr<(), ()>;

fn edges(n: u32, degree: u32) -> Vec<Edge> {
    let mut result = Vec::new();
    let mut state = 0x1234_5678u32;
    let mut row = Vec::new();
    for u in 0..n {
        row.clear();
        // A directed ring guarantees reachability. Vary locality and fanout.
        row.push((u + 1) % n);
        if degree == 0 {
            row.extend([(u + n - 1) % n, (u + 256) % n, (u + n - 256) % n]);
        } else {
            for _ in 1..degree {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                row.push(state % n);
            }
        }
        row.sort_unstable();
        row.dedup();
        result.extend(row.iter().map(|&v| (u, v)));
    }
    result
}

fn scan(g: &impl Dense) -> u64 {
    g.nodes()
        .map(|i| g.neighbors(i).map(u64::from).sum::<u64>())
        .sum()
}

fn native_bfs(g: &PetCsr) -> Vec<u32> {
    let mut bfs = petgraph::visit::Bfs::new(g, 0);
    let mut order = Vec::with_capacity(g.node_count());
    while let Some(u) = bfs.next(g) {
        order.push(u);
    }
    order
}

type Case<'a> = (&'static str, &'a mut dyn FnMut());

fn measure(task: &str, cases: &mut [Case<'_>]) {
    const SAMPLES: usize = 17;
    let mut times = vec![Vec::new(); cases.len()];
    for (_, run) in cases.iter_mut() {
        run();
    }
    for i in 0..SAMPLES {
        for j in 0..cases.len() {
            let k = (i + j) % cases.len();
            let start = Instant::now();
            cases[k].1();
            times[k].push(start.elapsed().as_secs_f64() * 1e3);
        }
    }
    for ((name, _), mut samples) in cases.iter().zip(times) {
        samples.sort_unstable_by(f64::total_cmp);
        println!(
            "{task:12} {name:16} {:8.3} ms  [{:.3}, {:.3}]",
            samples[8], samples[4], samples[12]
        );
    }
}

fn compare(n: u32, degree: u32) {
    let data = edges(n, degree);
    println!(
        "nodes={n} arcs={} degree_parameter={degree} median [Q1,Q3]",
        data.len()
    );
    let ours = DiGraph::from_edges(n, &data).unwrap();
    let pet = PetCsr::from_sorted_edges(&data).unwrap();
    let other: DirectedCsrGraph<u32> = GraphBuilder::new()
        .csr_layout(CsrLayout::Sorted)
        .edges(data.clone())
        .build();
    let p = indexed(n, |u| pet.neighbors_slice(u).iter().copied());
    let o = indexed(n, |u| other.out_neighbors(u).copied());
    assert!(ours.arcs().eq(data.iter().copied()));
    assert!(ours.arcs().eq(p.arcs()));
    assert!(ours.arcs().eq(o.arcs()));
    let order = ours.bfs(0).unwrap();
    assert_eq!(order.len(), n as usize);
    assert_eq!(order, p.bfs(0).unwrap());
    assert_eq!(order, o.bfs(0).unwrap());
    assert_eq!(order, native_bfs(&pet));

    // graph_builder also constructs the incoming index. Do not time that as equivalent work.
    measure(
        "build+drop",
        &mut [
            ("nodix", &mut || {
                black_box(DiGraph::from_edges(n, black_box(&data)).unwrap());
            }),
            ("petgraph CSR", &mut || {
                black_box(PetCsr::from_sorted_edges(black_box(&data)).unwrap());
            }),
        ],
    );
    measure(
        "scan",
        &mut [
            ("nodix", &mut || {
                black_box(scan(black_box(&ours)));
            }),
            ("petgraph CSR", &mut || {
                black_box(scan(black_box(&p)));
            }),
            ("graph_builder", &mut || {
                black_box(scan(black_box(&o)));
            }),
        ],
    );
    let [mut a, mut b, mut c] = [Bfs::default(), Bfs::default(), Bfs::default()];
    measure(
        "BFS reused",
        &mut [
            ("nodix", &mut || {
                black_box(a.run(black_box(&ours), 0).unwrap());
            }),
            ("petgraph CSR", &mut || {
                black_box(b.run(black_box(&p), 0).unwrap());
            }),
            ("graph_builder", &mut || {
                black_box(c.run(black_box(&o), 0).unwrap());
            }),
        ],
    );
    measure(
        "BFS fresh",
        &mut [
            ("nodix", &mut || {
                black_box(black_box(&ours).bfs(0).unwrap());
            }),
            ("petgraph native", &mut || {
                black_box(native_bfs(black_box(&pet)));
            }),
        ],
    );
    if std::env::var_os("NODIX_BFS_MARKS").is_some() {
        let mut bits = marks::BitBfs::default();
        assert_eq!(bits.run(&ours, 0).unwrap(), order);
        assert!(ours.arcs().eq(data.iter().copied()));
        let mut bytes = Bfs::default();
        assert_eq!(bytes.run(&ours, 0).unwrap(), order);
        measure(
            "BFS marks",
            &mut [
                ("byte", &mut || {
                    black_box(bytes.run(black_box(&ours), 0).unwrap());
                }),
                ("bit", &mut || {
                    black_box(bits.run(black_box(&ours), 0).unwrap());
                }),
            ],
        );
    }
}

fn main() {
    compare(65_536, 0);
    compare(262_144, 12);
}
