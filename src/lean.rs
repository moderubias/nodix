//! Emit standalone Lean 4 proofs for small, concrete instances.
//! No Lean runtime or FFI is needed to generate the file.

use nodix_algo::BfsExt;
use nodix_core::{Dense, InvalidNode};
use std::fmt::Write;

/// Certify that the BFS result contains exactly the reachable vertices.
/// The proof checks closure and gives an explicit path to each result vertex.
/// Lean checks the serialized graph, not the Rust implementation or BFS order.
pub fn reachability(graph: &impl Dense, start: u32) -> Result<String, InvalidNode> {
    let order = graph.bfs(start)?;
    let arcs: Vec<_> = graph.arcs().collect();
    let count = graph.node_count();
    let mut parent = vec![None; count as usize];
    // Choose the earliest predecessor in discovery order for each vertex.
    for &u in &order {
        for v in graph.neighbors(u) {
            parent[v as usize].get_or_insert(u);
        }
    }
    let mut proof = format!(
        "namespace Nodix\n\ndef size : Nat := {count}\ndef root : Nat := {start}\n\
         def arcs : List (Nat × Nat) := {arcs:?}\ndef result : List Nat := {order:?}\n"
    );
    proof.push_str(
        r#"
theorem bounds : root < size ∧ ∀ e ∈ arcs, e.1 < size ∧ e.2 < size := by decide

inductive Reachable : Nat → Prop where
  | start : Reachable root
  | step {u v} : Reachable u → (u, v) ∈ arcs → Reachable v

theorem exact_result (v : Nat) : Reachable v ↔ v ∈ result := by
  constructor
  · have closed : ∀ e ∈ arcs, e.1 ∈ result → e.2 ∈ result := by decide
    intro h
    induction h with
    | start => decide
    | step _ edge ih => exact closed _ edge ih
  · intro h
"#,
    );
    writeln!(proof, "    have r{start} : Reachable {start} := .start").unwrap();
    for &v in &order[1..] {
        let u = parent[v as usize].expect("a discovered node has a predecessor");
        writeln!(
            proof,
            "    have r{v} : Reachable {v} := .step r{u} (by decide)"
        )
        .unwrap();
    }
    proof.push_str(
        "    simp only [result, List.mem_cons, List.not_mem_nil] at h\n    rcases h with ",
    );
    proof.push_str(&"rfl | ".repeat(order.len()));
    proof.push_str("h\n    all_goals first | assumption | contradiction\n\nend Nodix\n");
    Ok(proof)
}
