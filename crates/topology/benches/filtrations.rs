//! Run just bench-topology, optionally setting NODIX_SNAP to a SNAP edge list.
use nodix_topology::{Edge, Filtration, FlagComplex, Interval, Persistence, TopologyError};
use std::hint::black_box;
use std::io::{BufWriter, Write};
use std::process::{Command, Stdio};
use std::time::Instant;

fn measure<T>(name: &str, mut work: impl FnMut() -> T) {
    black_box(work());
    let mut samples = [0.; 13];
    for sample in &mut samples {
        let start = Instant::now();
        black_box(work());
        *sample = start.elapsed().as_secs_f64() * 1000.;
    }
    samples.sort_unstable_by(f64::total_cmp);
    println!(
        "  {name:23} {:8.3} ms  [{:.3}, {:.3}]",
        samples[6], samples[3], samples[9]
    );
}

// Both programs start with canonical edges, precomputed times and all vertices
// born at zero. I/O, generation and comparison of the barcodes are untimed.
fn compare_external(n: u32, arcs: &[(u32, u32, f64)], d: &Persistence, h2: Option<&[Interval]>) {
    let mut child = Command::new("python3")
        .args(["-c", include_str!("compare.py")])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stream = BufWriter::new(child.stdin.take().unwrap());
    writeln!(
        stream,
        "{n} {} {} {} {}",
        arcs.len(),
        d.h0().len(),
        d.h1().len(),
        h2.map_or(-1, |b| b.len() as i64)
    )
    .unwrap();
    for &(u, v, t) in arcs {
        writeln!(stream, "{u} {v} {t}").unwrap();
    }
    for bar in d.h0().iter().chain(d.h1()).chain(h2.unwrap_or_default()) {
        writeln!(
            stream,
            "{} {}",
            bar.birth,
            bar.death.unwrap_or(f64::INFINITY)
        )
        .unwrap();
    }
    drop(stream);
    assert!(child.wait().unwrap().success());
}

fn run(name: &str, n: u32, edges: Vec<Edge>, motifs: bool) {
    let c = FlagComplex::from_edges(n, edges).unwrap();
    let weighted: Vec<_> = c
        .edges()
        .iter()
        .map(|&(u, v)| {
            let mut h = u.wrapping_mul(0x9e3779b9) ^ v.wrapping_mul(0x85ebca6b);
            h ^= h >> 16;
            (u, v, 1. + (h % 32) as f64)
        })
        .collect();
    let f = Filtration::from_edges(n, weighted.iter().copied()).unwrap();
    let d = f.persistence();
    let (b, s) = c.betti_with_stats();
    assert_eq!(b, d.betti_at(f64::INFINITY).unwrap());
    assert_eq!(s.triangles, d.stats().triangles);
    assert_eq!(s.triangles, c.triangles().count() as u64);
    let discrete = f.discrete_persistence();
    assert_eq!(discrete.h0(), d.h0());
    assert!(discrete.betti_at(f64::INFINITY).unwrap().b1 <= b.b1);
    if name == "grid" {
        assert_eq!(discrete.betti_at(f64::INFINITY).unwrap().b1, 0);
    }
    let ext = f.extended_cycles();
    assert_eq!(
        f.total_extended_h1(),
        ext.iter().map(|x| x.birth - x.death).sum::<f64>()
    );
    println!(
        "{name}: V={n}, E={}, H0={}, H1={}, final={b:?}, {:?}",
        c.edge_count(),
        d.h0().len(),
        d.h1().len(),
        d.stats()
    );
    measure("Nodix build + H0/H1", || {
        Filtration::from_edges(n, black_box(&weighted).iter().copied())
            .unwrap()
            .persistence()
    });
    let higher = std::env::var("NODIX_H2").ok().and_then(|limit| {
        let limit: usize = limit.parse().expect("NODIX_H2 must be a simplex budget");
        let p = match f.persistence_with_h2(limit) {
            Ok(p) => p,
            Err(TopologyError::SimplexLimit(_)) => {
                println!("  skipped H2, exceeds {limit} triangles + tetrahedra");
                return None;
            }
            Err(err) => panic!("H2 computation failed: {err}"),
        };
        assert_eq!(p.lower(), &d);
        println!(
            "  H2={}, tetrahedra={}, retained={}, final b2={}",
            p.h2().len(),
            p.tetrahedra(),
            p.retained_tetrahedra(),
            p.betti_at(f64::INFINITY).unwrap().b2
        );
        measure("Nodix build + H0-H2", || {
            Filtration::from_edges(n, black_box(&weighted).iter().copied())
                .unwrap()
                .persistence_with_h2(limit)
                .unwrap()
        });
        Some(p)
    });
    if std::env::var_os("NODIX_COMPARE").is_some() {
        compare_external(n, &weighted, &d, higher.as_ref().map(|p| p.h2()));
    }
    measure("H0/H1 prepared", || black_box(&f).persistence());
    measure("unweighted ranks", || black_box(&c).betti());
    measure("discrete H0/H1", || black_box(&f).discrete_persistence());
    measure("extended pairs", || black_box(&f).extended_cycles());
    measure("extended total", || black_box(&f).total_extended_h1());
    if motifs {
        measure("motifs + 6 features", || {
            black_box(&c).chordless_cycles().features()
        });
    }
}

fn snap(path: &std::ffi::OsStr) -> (u32, Vec<Edge>) {
    let content = std::fs::read_to_string(path).unwrap();
    let mut ids = Vec::new();
    let mut edges = Vec::new();
    for line in content
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let mut it = line.split_whitespace().map(|v| v.parse::<u32>().unwrap());
        let (u, v) = (it.next().unwrap(), it.next().unwrap());
        ids.extend([u, v]);
        if u != v {
            edges.push((u.min(v), u.max(v)));
        }
    }
    ids.sort_unstable();
    ids.dedup();
    edges.sort_unstable();
    edges.dedup();
    let index = |v| u32::try_from(ids.binary_search(&v).unwrap()).unwrap();
    let pairs = edges
        .into_iter()
        .map(|(u, v)| (index(u), index(v)))
        .collect();
    (u32::try_from(ids.len()).unwrap(), pairs)
}

fn main() {
    println!("Median milliseconds [Q1, Q3] over 13 runs");
    let side = 96;
    let n = side * side;
    let grid = (0..n)
        .flat_map(|u| {
            [
                (u % side + 1 < side).then_some((u, u + 1)),
                (u + side < n).then_some((u, u + side)),
            ]
            .into_iter()
            .flatten()
        })
        .collect();
    run("grid", n, grid, true);
    let n = 8192;
    run(
        "ladder",
        n,
        (0..n - 1)
            .map(|u| (u, u + 1))
            .chain((0..n - 2).map(|u| (u, u + 2)))
            .collect(),
        true,
    );
    let n = 120;
    run(
        "complete",
        n,
        (0..n).flat_map(|u| (0..u).map(move |v| (v, u))).collect(),
        false,
    );
    let n = 4096;
    run(
        "band",
        n,
        (0..n)
            .flat_map(|u| (u + 1..(u + 13).min(n)).map(move |v| (u, v)))
            .collect(),
        false,
    );
    if let Some(path) = std::env::var_os("NODIX_SNAP") {
        let (n, edges) = snap(&path);
        run("SNAP", n, edges, true);
    }
}
