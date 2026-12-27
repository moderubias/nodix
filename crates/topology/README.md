# nodix-topology

Flag persistence through H2, extended cycle persistence, path homology and chordless motifs.

Use `Filtration::from_edges` for weighted undirected graphs or `FlagComplex::from_edges` for simple graphs. Homology is over F₂. The H₂ computation takes an explicit triangle and tetrahedron budget. See the [mathematical conventions](https://github.com/moderubias/nodix/blob/main/docs/topology.md).

```toml
[dependencies]
nodix-topology = "0.1.0"
```

[API documentation](https://docs.rs/nodix-topology) · [Nodix workspace and examples](https://github.com/moderubias/nodix)

## License

**[Kiyoshima Open License](https://github.com/moderubias/kiyoshima-licensing#profiles)** profile.
Choose [MIT](LICENSES/MIT.txt) or [Apache-2.0](LICENSES/Apache-2.0.txt).
The [passport](KIYOSHIMA.json) records the choice without adding conditions.
