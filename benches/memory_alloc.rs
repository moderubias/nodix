//! Separate binary so the counting allocator cannot distort the timed benchmark.
#![forbid(unsafe_code)]
mod support;
use nodix::core::Dense;
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use std::alloc::System;
use support::*;

#[global_allocator]
static ALLOCATOR: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

fn record<T>(shape: &str, n: usize, phase: &str, work: impl FnOnce() -> T) -> T {
    let span = Region::new(ALLOCATOR);
    let value = std::hint::black_box(work());
    let stats = span.change();
    let rss = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kb = rss
        .lines()
        .find(|line| line.starts_with("VmRSS:"))
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("NA");
    println!(
        "{shape},{n},{phase},{},{},{},{},{kb}",
        stats.allocations, stats.reallocations, stats.bytes_allocated, stats.bytes_deallocated
    );
    value
}

fn main() {
    let sizes: &[usize] = if std::env::var_os("NODIX_EXTENDED").is_some() {
        &[512, 8192, 32768]
    } else {
        &[256, 2048]
    };
    println!(
        "shape,vertices,phase,allocations,reallocations,requested_bytes,freed_bytes,process_rss_kib"
    );
    for shape in SHAPES {
        for &n in sizes {
            let f = record(shape, n, "build", || build(shape, n));
            let g = f.history.view();
            let p = record(shape, n, "pack", || g.pack().unwrap());
            assert_eq!(p.csr().node_count() as usize, n);
            let fresh = record(shape, n, "fresh", || select(g, &f));
            assert_eq!(fresh, select(&p, &f));
            let mut workspace = nodix::memory::Search::new(LIMITS).workspace();
            let mut run = || {
                workspace
                    .best_first(g, f.start, |_| true, &f.table, |_, x| Ok(x[0]))
                    .unwrap()
            };
            assert_eq!(fresh, run());
            let reused = record(shape, n, "warm", run);
            assert_eq!(fresh, reused);
            assert_eq!(fresh.work().selected, LIMITS.nodes);
        }
    }
}
