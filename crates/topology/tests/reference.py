"""Compare flag diagrams and edge-based extended H1 with GUDHI's vertex API."""
import math
import sys
import gudhi


def compare(actual, expected, label):
    if len(actual) != len(expected):
        raise AssertionError((label, len(actual), len(expected)))
    # Inputs are integral. GUDHI rescales coordinates for extended persistence.
    for a, b in zip(sorted(actual), sorted(expected)):
        if not all(math.isclose(x, y, rel_tol=0, abs_tol=1e-8) for x, y in zip(a, b)):
            raise AssertionError((label, a, b))


def extended(n, edges):
    if len({t for u, v, t in edges}) < 2:
        return []
    # Degree-splitting subdivision from Ferrà Marcús et al. Each incidence
    # becomes a vertex, and copies of the original vertex form a sorted path.
    graph = gudhi.SimplexTree()
    paths = [[] for _ in range(n)]
    for i, (u, v, t) in enumerate(edges):
        for slot, vertex in ((2 * i, u), (2 * i + 1, v)):
            paths[vertex].append((t, slot))
            graph.insert([slot], filtration=t)
        graph.insert([2 * i, 2 * i + 1], filtration=t)
    for path in paths:
        path.sort()
        for (_, a), (time, b) in zip(path, path[1:]):
            graph.insert([a, b], filtration=time)
    graph.extend_filtration()
    minus = graph.extended_persistence(homology_coeff_field=2, min_persistence=1e-8)[3]
    return [pair for dim, pair in minus if dim == 1]


def read_pairs(n):
    return [tuple(map(float, input().split())) for _ in range(n)]


for trial, header in enumerate(sys.stdin):
    n, m, n0, n1, n2, ext = map(int, header.split())
    flag = gudhi.SimplexTree()
    for i in range(n):
        flag.insert([i], filtration=float(input()))
    edges = [tuple(map(int, input().split())) for _ in range(m)]
    for u, v, time in edges:
        flag.insert([u, v], filtration=time)
    flag.expansion(3)
    bars = flag.persistence(homology_coeff_field=2, persistence_dim_max=flag.dimension() < 3)
    for dim, count in enumerate([n0, n1, n2]):
        compare([pair for k, pair in bars if k == dim], read_pairs(count), (trial, dim))
    compare(extended(n, edges), read_pairs(ext), (trial, "extended H1"))
if trial != 255:
    raise AssertionError("incomplete test stream")
print(f"GUDHI {gudhi.__version__}: {trial + 1} flag H0–H2 and extended diagrams agree")
