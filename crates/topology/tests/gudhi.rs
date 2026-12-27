//! Optional independent cross-check. The library never links to Python.
use nodix_core::Dense;
use nodix_topology::FlagComplex;
use std::io::{BufWriter, Write};
use std::process::{Command, Stdio};

#[test]
#[ignore = "requires Python with GUDHI, run just gudhi"]
fn gudhi_flag_and_degree_splitting() {
    let mut child = Command::new("python3")
        .args(["-c", include_str!("reference.py")])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufWriter::new(child.stdin.take().unwrap());
    let mut state = 0x2468ace1u32;
    let mut next = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        state >> 8
    };
    for trial in 0..256 {
        let n = 1 + next() % 32;
        let mut edges = Vec::new();
        for u in 0..n {
            for v in 0..u {
                if next() % 100 < trial % 101 {
                    edges.push((u, v));
                }
            }
        }
        let c = FlagComplex::from_edges(n, edges).unwrap();
        let f = if trial % 4 == 0 {
            let vertices: Vec<_> = (0..n).map(|_| (next() % 12) as f64 - 6.).collect();
            c.lower_star(&vertices).unwrap()
        } else {
            c.filtration_by(|_, _| (next() % (trial + 1)) as f64)
                .unwrap()
        };
        let d = f.persistence_with_h2(100_000).unwrap();
        assert_eq!(d.lower(), &f.persistence());
        let pairs = f.extended_cycles();
        writeln!(
            out,
            "{} {} {} {} {} {}",
            c.node_count(),
            c.edge_count(),
            d.h0().len(),
            d.h1().len(),
            d.h2().len(),
            pairs.len()
        )
        .unwrap();
        for t in f.vertex_times() {
            writeln!(out, "{t}").unwrap();
        }
        for (&(u, v), t) in c.edges().iter().zip(f.edge_times()) {
            writeln!(out, "{u} {v} {t}").unwrap();
        }
        for bar in d.h0().iter().chain(d.h1()).chain(d.h2()) {
            writeln!(out, "{} {}", bar.birth, bar.death.unwrap_or(f64::INFINITY)).unwrap();
        }
        for bar in pairs {
            writeln!(out, "{} {}", bar.birth, bar.death).unwrap();
        }
    }
    out.flush().unwrap();
    drop(out);
    assert!(child.wait().unwrap().success());
}
