# Nodix

[crates.io](https://crates.io/crates/nodix) · [Документация API](https://docs.rs/nodix)

```sh
cargo add nodix
```

Модульная графовая библиотека для Rust. Один алгоритм работает на компактном CSR, чужом хранилище или графе, вычисляемом функцией. Граф можно исследовать без копирования в общий контейнер.

```rust
use nodix::prelude::*;

fn main() -> Result<(), InvalidNode> {
    let g = Graph::from_edges(5, [(0, 1), (1, 2), (2, 0), (2, 3)])?;
    assert_eq!(g.betti()?, Betti { b0: 2, b1: 1 });
    assert_eq!(g.filter_edges(|_, v| v != 3).bfs(0)?, [0, 1, 2]);
    Ok(())
}
```

Первый аргумент сохраняет изолированные вершины. Здесь вершина 4 образует отдельную компоненту. Обычный `betti()` считает треугольник контуром. У `g.flag_complex()?.betti()` тот же треугольник уже заполнен, поэтому β₁ равна нулю.

## Когда появляется и исчезает отверстие

Пусть четыре стороны квадрата появляются при пороге 1, а диагональ при 3. Во флаговом комплексе диагональ добавляет две треугольные грани и заполняет квадрат.

```rust
use nodix::prelude::*;

fn main() -> Result<(), TopologyError> {
    let f = Filtration::from_edges(4, [
        (0, 1, 1.), (1, 2, 1.), (2, 3, 1.), (3, 0, 1.), (0, 2, 3.),
    ])?;
    let (diagram, cycles) = f.persistence_with_cycles();
    assert_eq!(diagram.betti_at(1.)?.b1, 1);
    assert_eq!(diagram.betti_at(3.)?.b1, 0);
    assert_eq!(cycles[0].interval.death, Some(3.));
    assert_eq!(cycles[0].edges, [(0, 1), (0, 3), (1, 2), (2, 3)]);
    Ok(())
}
```

| Исследовательский вопрос | Вызов |
|---|---|
| Сколько независимых циклов в мультиграфе? | `g.betti()?` |
| Какие циклы остаются после заполнения клик? | `g.flag_complex()?.betti()` |
| Что меняется при заполнении также и квадратов? | `f.discrete_persistence()` |
| Как направление дуг влияет на циклы? | `digraph.path_betti()?` |
| Когда появляются полости? | `f.persistence_with_h2(limit)?.h2()` |
| Какие признаки дают циклы без хорд? | `g.flag_complex()?.chordless_cycles().features()` |
| Как меняется поток по рёбрам? | `complex.hodge::<f64>()?.rayleigh(&flow)?` с `kernix` |

[Математические модели, соглашения и статьи](https://github.com/moderubias/nodix/blob/main/docs/topology.md) · [Пример с октаэдром](https://github.com/moderubias/nodix/blob/main/examples/topology.rs) · [Поток на двух масштабах](https://github.com/moderubias/nodix/blob/main/examples/hodge.rs)

## Как выбрать вход

| Данные | API |
|---|---|
| Пары вершин с ID от 0 до n − 1 | `Graph::from_edges(n, edges)` или направленный `DiGraph::from_edges(n, edges)` |
| Метки, свойства, веса | `Graph::builder()` или `DiGraph::builder()` |
| Существующие массивы CSR | `CsrView::new(&offsets, &targets)?` проверяет границы один раз |
| Своя функция смежности | `indexed(n, neighbors)` для плотных ID, реализация `Neighbors` для остальных |
| Существующий petgraph | `Pet(&graph).walk_bfs(start)` с исходным типом ID |
| Разреженные ключи для анализа топологии | `CompactGraph::from_graph(&graph, keys)?` или `Pet(&stable).compact()?` |
| Матрица Kernix | `rows_as_graph(&matrix)?` интерпретирует строки как источники |

### Данные отдельно от топологии

```rust
use nodix::prelude::*;

fn main() -> Result<(), InvalidNode> {
    let mut b = DiGraph::builder();
    let a = b.add_node("A");
    let z = b.add_node("Z");
    let edge = b.add_edge(a, z, 0.25f32);
    b.add_edge(a, z, 0.75);
    let mut g = b.build()?;
    g.weights_mut()[edge] = 0.5;
    assert_eq!(g.outgoing(a).map(|arc| *arc.weight).sum::<f32>(), 1.25);
    assert_eq!(g.bfs(a)?, [a, z]);
    Ok(())
}
```

После сборки связи фиксированы. Обычный обход читает только смещения и цели. Вершины и рёбра получают ID в порядке добавления. Для внешних колонок `from_edges_indexed` возвращает отображение из позиции CSR в исходный номер ребра.

### Собственный граф и алгоритм

```rust
use nodix::prelude::*;

fn two_hop_walks<G: Neighbors>(g: &G, u: G::Node) -> usize {
    g.neighbors(u).map(|v| g.neighbors(v).count()).sum()
}

let line = indexed(1_000_000, |u| (u < 999_999).then_some(u + 1));
assert_eq!(two_hop_walks(&line, 0), 1);
assert!(line.walk_bfs(0).take(3).eq([0, 1, 2]));
```

В [примере расширения](https://github.com/moderubias/nodix/blob/main/examples/interop.rs) тот же алгоритм добавляется методом ко всем графам, включая `StableDiGraph` с пропущенными ID. В другую сторону доступен `petgraph::algo::has_path_connecting(&g, a, b, None)` для CSR Nodix.

### Сообщения для GNN через Kernix

С фичей `kernix` граф строит оператор один раз. Для ребра `u → v` вес попадает в `M[v, u]`. Строка `v` результата содержит сумму входящих сообщений. Явно добавляйте нормировку и петли, если они нужны модели.

```rust
use nodix::prelude::*;
use nodix::math::kernix::matrix;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let g = DiGraph::from_edges(3, [(0, 2), (1, 2), (1, 2)])?;
    let m = g.message_matrix()?;
    let x = matrix![1.0f32, 2.; 3., 4.; 5., 6.]?;
    let y = m.matmul_dense(&x)?;
    assert_eq!(y.storage_slice(), &[0., 0., 0., 0., 7., 10.]);
    Ok(())
}
```

`weighted_message_matrix()` учитывает индивидуальные веса. `message_matrix_by(|u, v| ...)` вычисляет их по концам. Изменение весов требует пересборки оператора. Это прямой проход агрегации. Обучение GNN и GAN, градиенты по рёбрам и генерация топологии пока не реализованы.

## Подключение и проверка

По умолчанию включены `csr`, `algo` и `topology`, без сторонних зависимостей времени выполнения. Опциональные фичи — `petgraph`, `kernix`, `lean`. Для одних интерфейсов достаточно `default-features = false` или отдельного `nodix-core` с `no_std`.

```toml
[dependencies]
nodix = { version = "0.1.0", features = ["kernix", "petgraph"] }
```

- `just ci` запускает форматирование в режиме проверки, Clippy, тесты, сборку документации и примеры.
- `just bench` сравнивает хранилища и алгоритмы. См. [методику и результаты](https://github.com/moderubias/nodix/blob/main/docs/benchmarks.md).
- `just bench-topology` измеряет топологические алгоритмы. [Сравнение с GUDHI и Ripser.py](https://github.com/moderubias/nodix/blob/main/docs/topology-benchmarks.md) воспроизводится через `just compare-topology`.
- `just gudhi` сверяет H₀–H₂ и расширенные пары H₁ на 256 входах. Внешние сравнения запускают Python через `uv` в отдельном окружении.
- `just lean` требует Lean 4 в PATH и проверяет [достижимость](https://github.com/moderubias/nodix/blob/main/examples/certificate.rs) и [леммы о сокращении границ](https://github.com/moderubias/nodix/blob/main/proofs/Lune.lean).
- [Контракты API и направления исследований](https://github.com/moderubias/nodix/blob/main/docs/design.md) описывают границы текущего прототипа.

[Kiyoshima Open](https://github.com/moderubias/nodix/blob/main/KIYOSHIMA.json) · [MIT OR Apache-2.0](https://github.com/moderubias/nodix/blob/main/LICENSE)
