# Revisioned graph verification

Local verification for Nodix 0.1.2, based on `16b77c7` (2026-12-27). The baseline was clean. Pre-change `just ci`, `just lean`,
`just gudhi` and the existing traversal benchmark passed. The checkout had no
GitHub Actions workflow at that revision.

| Requirement | Implementation | Check | Local status |
| --- | --- | --- | --- |
| Stable IDs, rollback, incident removal and payload history | [Journal](../src/memory/journal.rs) | [Transactions](../tests/memory.rs), internal overflow test | Pass |
| Prefix equivalence, changed current answer and old-index rejection | [Historical views](../src/memory/journal.rs) | [Adversarial suffix](../tests/causality.rs) | Pass |
| Replayed graph and incremental relation counts | [Ordered changes](../src/memory/journal.rs) | [1,440 edits and random prefixes](../tests/revision_oracle.rs) | Pass |
| Raw work limits, rank ties, global frontier and external failures | [Search](../src/memory/search.rs) | [Virtual star and bounds](../tests/search.rs), [linear oracle](../tests/revision_oracle.rs) | Pass |
| Reordered attributes, lineage, filters and layout mismatch | [Packing](../src/memory/packed.rs) | [Snapshot checks](../tests/packing.rs) | Pass |
| Directed messages and reverse aggregation | [Kernix binding](../src/memory/math.rs) | [Independent multichannel sums and stale bindings](../tests/memory_math.rs) | Pass |
| Directed and explicitly undirected analysis | [Analysis example](../examples/memory_topology.rs) | Executed in `just ci` with bounded path, H₂ and Hodge operations | Pass |
| Existing API and external consumer | [Feature checks](../ci/features.sh) | [Original API tests](../tests/api.rs), [standalone client](../ci/consumer.sh) | Pass |
| Fixed-work scaling and allocation counts | [Measurements](memory-benchmarks.md) | `just bench-memory`, `just bench-memory-full` | Pass |
| External references | [GUDHI oracle](../crates/topology/tests/gudhi.rs) | `just gudhi` on 256 graphs, `just compare-topology` with synthetic and SNAP inputs | Pass within limits |
| Lean | [BFS certificate](../examples/certificate.rs), [link lemmas](../proofs/Lune.lean) | `just lean` with Lean 4.37.1 | Pass for stated claims |
| License and package boundaries | [Profile](README-LICENSING.md) | `klicense verify-project`, [file selection](../ci/package-list.sh), local Cargo packaging | Pass |
| Hosted pipeline | [CI](../.github/workflows/ci.yml) | Local actionlint 1.7.12 and shellcheck | Syntax checked. See [hosted runs](https://github.com/moderubias/nodix/actions/workflows/ci.yml) for live status |

## Scope of verification

- A clean tree reconstructed from the baseline archive and the public diff
  passed `just ci` and `cargo test --locked --workspace --all-features --release`.
  The normally ignored GUDHI test ran separately.
- The full local feature sweep compiled 96 effective configurations, since
  enabling `lean` also enables `algo`. The main workflow checks the smaller
  representative matrix in `ci/features.sh`. The default facade plus memory
  also compiled for wasm32-unknown-unknown and aarch64-unknown-linux-gnu.
  The standalone core compiled for thumbv7em-none-eabi.
- `just compare-topology` used `NODIX_H2=1500000` and the verified
  [ca-GrQc input](topology-benchmarks.md#reproduce). The K₁₂₀ H₂ case exceeds
  that budget and was skipped in all three implementations.
- `cargo package --locked --offline --workspace --all-features --allow-dirty`
  verifies local archives against a temporary registry. It does not publish
  them. A separate consumer must verify the public release.

The reference algorithms are independent implementations on bounded inputs.
The proofs establish only the exported reachability claim and local link
identities. They do not prove all journal operations or all library code.
