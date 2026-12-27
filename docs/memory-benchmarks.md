# Revisioned graph measurements

CPU measurements on 2026-12-27. See [times and quartiles](results/memory.csv),
[allocation counters](results/memory-alloc.csv) and [the new traversal runs](results/bfs-profile.csv).
The earlier [CSR](benchmarks.md) and [topology](topology-benchmarks.md) datasets remain separate.

## Short queries

Median nanoseconds per best-first selection, using a warmed `SearchWorkspace`.
The start and visible neighborhood stay fixed as the graph grows.

| Shape | V = 512 | V = 8,192 | V = 32,768 | Raw arcs | Feature reads / scores |
| --- | ---: | ---: | ---: | ---: | ---: |
| Chain | 205.2 | 233.9 | 250.1 | 3 | 3 / 3 |
| Hub | 1,612.3 | 1,818.3 | 1,977.1 | 32 | 32 / 32 |
| Random | 394.9 | 412.0 | 435.6 | 6 | 6 / 6 |
| Periodic | 393.9 | 425.2 | 414.2 | 6 | 6 / 6 |

The backend is a prepared journal index. `live_search` uses that same index
with fresh scratch, `packed_search` queries a separately prepared CSR through
stable IDs, and `read_selected` includes the fresh search and four borrowed
payload reads. At 32,768 vertices on the random input, medians were 508.4 ns,
583.3 ns and 556.1 ns respectively. Stable-ID conversion has a cost. Repacking
for one query would add about 15 ms. Equal work counts do not imply constant
latency because tree lookups, caches and the allocator still matter.

## Setup and operations

Random input, V = 32,768 and E = 65,533. Median [Q1, Q3] per operation.

| Phase | Time |
| --- | ---: |
| Insert one vertex and one edge in a commit | 526.6 [512.0, 627.2] ns |
| Update one payload version and one edge in a commit | 390.4 [367.4, 431.8] ns |
| Delete one vertex and its one edge | 518.8 [516.7, 549.8] ns |
| Stream up to 32 neighbors of the fixed start | 39.8 [39.8, 39.8] ns |
| Prepare the historical prefix | 28.18 [27.89, 29.73] ms |
| Pack keys, payload references, topology and slots | 15.05 [13.84, 16.04] ms |
| Select and coalesce the directed projection | 19.76 [17.60, 21.08] ms |
| Construct the message matrix | 0.671 [0.646, 0.702] ms |
| Bind four feature channels | 0.756 [0.561, 0.806] ms |
| Reuse the matrix for MX | 0.422 [0.421, 0.426] ms |
| Reuse its transpose for MᵀX | 0.562 [0.499, 0.608] ms |

The full run checks the historical answer, arc order, packed results, workspace
results and both matrix directions against direct arc sums before timing. The
read prefix precedes one additional isolated vertex. The mutation batches use
fresh keys, retain prior log entries and undo the added vertices by explicit
cascade. They do not measure deleting a high-degree center.

### Memory accounting

The CSR topology alone has 524,284 useful bytes on the large random graph
(8 bytes per row offset, 4 per target). The separate counting binary reports
16,186,988 requested bytes during packing and 5,766,928 bytes freed before the
packing was dropped. These numbers include temporary maps and aligned metadata.
The process RSS sample after that packing was 65,260 KiB. It includes the
fixture, allocator retention, code and earlier phases. It is neither the peak
working set nor an allocation count for the graph.

The counting run uses dev-only `stats_alloc` 0.1.10 over the system allocator.
Requested bytes include positive realloc growth. The `build` phase includes
the feature table. A fresh query allocated 748 bytes on the chain, random and
periodic cases and 5,836 on the hub. Reuse left one 64-byte ID vector on every
case. The timing binary has no counting allocator. On non-Linux hosts the
optional /proc RSS sample is reported as NA.

## Reproduction

```sh
export CARGO_BUILD_JOBS=2
taskset -c 2 just bench-memory
taskset -c 2 just bench-memory-full
for i in 1 2 3 4 5; do
    NODIX_BFS_MARKS=1 taskset -c 2 just bench
done
```

- Host: Intel Core i3-1215U, Linux x86-64, logical CPU 2, powersave governor,
  7.5 GiB RAM. Rust 1.99.1, Cargo 1.99.1, bench profile, Kernix 0.14.1.
  Use an available CPU on your host. No latency thresholds are enforced.
- [Inputs](../benches/support/mod.rs): one link to the predecessor, a star
  rooted at 0, a chain with one additional older endpoint from a fixed LCG
  (seed 0x5EED0137), or a chain with an additional link 12 positions back.
  Start at 63 except for the star. The limits are B=4, A=32, S=32 and H=3.
  The score is the first of four f64 channels, the ordinal modulo 31.
- [Timing](../benches/memory.rs): shapes in table order, sizes increasing,
  phases in CSV order, one warm-up per phase. Smoke sizes 256 and 2,048 use
  five samples. Full sizes use nine. Repeated short calls use batches of
  100 or 1,000 including output drop. Setup and matrix calls are timed singly
  before dropping their output. Edits use batches of 64. Each quartile is
  the corresponding order statistic of the sample means.
- `query_*` columns describe the common selection workload, including when
  printed on a setup row. They do not count setup operations.

## Dense BFS profile

Before changing any traversal, the existing large random benchmark gave a
median of 25.811 ms for reused Nodix BFS. A 500 Hz gperftools 2.19.3 CPU profile
of the full comparison attributed 448 of 1,305 samples to the inlined u8 slice
access. All three reused traversals share that code. Sampling does not separate
memory stalls from bounds checks. For reproduction on Linux with libprofiler,
build the benchmark binary with debug line tables and run it directly.

```sh
cargo rustc --profile bench --bench compare --locked --message-format=json -- \
    -C strip=none -C debuginfo=2 -C force-frame-pointers=yes > target/profile.jsonl
bin=$(jq -r 'select(.target.name=="compare" and .executable!=null)|.executable' target/profile.jsonl | tail -1)
taskset -c 2 env CPUPROFILE_FREQUENCY=500 CPUPROFILE="$PWD/target/bfs.prof" LD_PRELOAD=libprofiler.so "$bin"
```

The [benchmark-only alternative](../benches/support/marks.rs) packs 64 flags per
word and preserves endpoint checks. After verifying equal discovery order,
the harness rotates case order for 17 samples per run. Five median-of-median
results on the two original graphs follow, in milliseconds.

| Reused traversal | Local | Random |
| --- | ---: | ---: |
| Same BFS on Nodix CSR | 0.353 | 18.447 |
| Same BFS on petgraph 0.8.3 CSR | 0.357 | 19.055 |
| Same BFS on graph_builder 0.4.2 | 0.351 | 17.684 |
| Byte flags, head-to-head | 0.350 | 19.446 |
| Bit flags, head-to-head | 0.500 | 23.006 |

Bit flags lost all five paired runs on each input, so the public traversal
remains unchanged. The original heavily loaded run in [the earlier report](benchmarks.md)
had a much wider spread. Differences across sessions are not optimization gains.
GUDHI and Ripser.py measurements in the separate topology report cover their
specified public interfaces, prepared arrays or COO matrices, and native kernels.
They say nothing about the latency of journal reads.
