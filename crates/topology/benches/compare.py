"""Compare complete barcodes before timing the two public Python APIs."""
from time import perf_counter
import gudhi
import numpy as np
import ripser
from scipy.sparse import coo_matrix

n, m, n0, n1, n2 = map(int, input().split())
vertices = np.arange(n, dtype=np.int32).reshape(1, n)
zero = np.zeros(n)
data = np.array([list(map(float, input().split())) for _ in range(m)])
edges = data[:, :2].T.astype(np.int32)
times = data[:, 2].copy()
sparse = coo_matrix((times, (edges[0], edges[1])), shape=(n, n))
reference = [
    sorted(tuple(map(float, input().split())) for _ in range(size))
    for size in (n0, n1, n2) if size >= 0
]


def simplex_tree(k):
    tree = gudhi.SimplexTree()
    tree.insert_batch(vertices, zero)
    tree.insert_batch(edges, times)
    tree.expansion(k + 1)
    tree.compute_persistence(homology_coeff_field=2, persistence_dim_max=tree.dimension() <= k)
    return tuple(tree.persistence_intervals_in_dimension(d) for d in range(k + 1))


def rips(k):
    return ripser.ripser(sparse, distance_matrix=True, maxdim=k, coeff=2, thresh=32)["dgms"]


for dim in range(1, len(reference)):
    for label, run in [("GUDHI " + gudhi.__version__, simplex_tree), ("Ripser.py " + ripser.__version__, rips)]:
        result = run(dim)
        if [sorted(map(tuple, bars)) for bars in result] != reference[:dim + 1]:
            raise AssertionError(f"{label} returned different barcodes")
        times_ms = []
        for _ in range(13):
            start = perf_counter()
            run(dim)
            times_ms.append((perf_counter() - start) * 1000)
        times_ms.sort()
        print(f"  {label} H0-H{dim} {times_ms[6]:8.3f} ms  [{times_ms[3]:.3f}, {times_ms[9]:.3f}]")
