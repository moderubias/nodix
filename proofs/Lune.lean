/-!
The local link reduction used by Nodix. Work over F₂ by testing boundaries
against arbitrary Boolean cochains. Earlier faces are assumed to vanish.
The graph order, enumeration and numerical implementation are outside this lemma.
-/

namespace Nodix

variable {V W : Type}

/-- The parity of a triangle boundary against an edge cochain. -/
def tri (e : V → V → Bool) (u v x : V) : Bool :=
  e u v ^^ e u x ^^ e v x

/-- The parity of a tetrahedron boundary against a triangle cochain. -/
def tet (t : V → V → V → Bool) (u v x y : V) : Bool :=
  t u v x ^^ t u v y ^^ t u x y ^^ t v x y

private theorem xor_zero (a b : Bool) : (a ^^ b) = false → a = b := by
  intro h
  exact Bool.xor_left_inj.mp (h.trans (Bool.xor_self b).symm)

private theorem cancel (a b : Bool) : (a ^^ (a ^^ b)) = b := by
  rw [← Bool.xor_assoc, Bool.xor_self, Bool.false_xor]

theorem tri_exchange (e : V → V → Bool) (u v x y : V)
    (hu : tri e u x y = false) (hv : tri e v x y = false) :
    tri e u v x = tri e u v y := by
  apply xor_zero
  calc
    _ = (tri e u x y ^^ tri e v x y) := by
      unfold tri
      simp only [Bool.xor_comm, Bool.xor_left_comm,
        cancel, Bool.xor_self, Bool.false_xor]
    _ = false := by rw [hu, hv, Bool.xor_false]

theorem tet_exchange (t : V → V → V → Bool) (u v x a b : V)
    (huv : tet t u v a b = false) (hux : tet t u x a b = false)
    (hvx : tet t v x a b = false) :
    tet t u v x a = tet t u v x b := by
  apply xor_zero
  calc
    _ = (tet t u v a b ^^ tet t u x a b ^^ tet t v x a b) := by
      unfold tet
      simp only [Bool.xor_comm, Bool.xor_left_comm,
        cancel, Bool.xor_self, Bool.false_xor]
    _ = false := by rw [huv, hux, hvx, Bool.xor_false, Bool.xor_false]

/-- Paths only use edges of the earlier link. -/
inductive Path (adj : W → W → Prop) : W → W → Prop where
  | refl (a : W) : Path adj a a
  | step {a b c : W} : Path adj a b → adj b c → Path adj a c

/-- At least one representative per connected component. -/
def Covers (adj : W → W → Prop) (keep : W → Prop) : Prop :=
  ∀ w, ∃ r, keep r ∧ Path adj r w

theorem reduce_link {adj : W → W → Prop} {keep : W → Prop}
    (cover : Covers adj keep) (value : W → Bool)
    (same : ∀ a b, adj a b → value a = value b) :
    (∀ x, value x = false) ↔ (∀ r, keep r → value r = false) := by
  constructor
  · exact fun h r _ => h r
  · intro retained w
    obtain ⟨r, hr, path⟩ := cover w
    have eq : value r = value w := by
      induction path with
      | refl => rfl
      | step _ edge ih => exact ih.trans (same _ _ edge)
    exact eq.symm.trans (retained r hr)

/-- For triangles sharing the latest edge uv, the tests on the retained
triangles imply all tests, assuming all earlier triangle tests. -/
theorem triangle_reduction {adj : W → W → Prop} {keep : W → Prop}
    (cover : Covers adj keep) (e : V → V → Bool) (u v : V) (vertex : W → V)
    (earlier : ∀ a b, adj a b →
      tri e u (vertex a) (vertex b) = false ∧
      tri e v (vertex a) (vertex b) = false) :
    (∀ x, tri e u v (vertex x) = false) ↔
      (∀ r, keep r → tri e u v (vertex r) = false) := by
  apply reduce_link cover (fun w => tri e u v (vertex w))
  intro a b edge
  exact tri_exchange e u v _ _ (earlier a b edge).1 (earlier a b edge).2

/-- The analogous test for tetrahedra sharing the latest triangle uvx. -/
theorem tetrahedron_reduction {adj : W → W → Prop} {keep : W → Prop}
    (cover : Covers adj keep) (t : V → V → V → Bool) (u v x : V) (vertex : W → V)
    (earlier : ∀ a b, adj a b →
      tet t u v (vertex a) (vertex b) = false ∧
      tet t u x (vertex a) (vertex b) = false ∧
      tet t v x (vertex a) (vertex b) = false) :
    (∀ w, tet t u v x (vertex w) = false) ↔
      (∀ r, keep r → tet t u v x (vertex r) = false) := by
  apply reduce_link cover (fun w => tet t u v x (vertex w))
  intro a b edge
  obtain ⟨h₁, h₂, h₃⟩ := earlier a b edge
  exact tet_exchange t u v x _ _ h₁ h₂ h₃

end Nodix
