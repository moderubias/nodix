# nodix-csr

Compact directed and undirected CSR graphs with stable edge attributes and dense ID maps.

Use `Graph` or `DiGraph` to build an immutable CSR, `CsrView` for borrowed buffers, and `CompactGraph` to map arbitrary keys to dense IDs. The optional `petgraph` feature lets petgraph algorithms traverse Nodix storage.

```toml
[dependencies]
nodix-csr = "0.1.0"
```

[API documentation](https://docs.rs/nodix-csr) · [Nodix workspace and examples](https://github.com/moderubias/nodix)

## License

**[Kiyoshima Open License](https://github.com/moderubias/kiyoshima-licensing#profiles)** profile.
Choose [MIT](LICENSES/MIT.txt) or [Apache-2.0](LICENSES/Apache-2.0.txt).
The [passport](KIYOSHIMA.json) records the choice without adding conditions.
