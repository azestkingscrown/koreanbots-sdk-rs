# Contributing to `koreanbots-sdk-rs`

Thank you for contributing to `koreanbots-sdk-rs`!

## Architectural Guarantees

1. **Zero runtime/OS coupling in `koreanbots-core`**: Default dependencies of `crates/core` must not include `tokio`, `reqwest`, `getrandom`, or `std::time::SystemTime::now()`, and everything must compile to `wasm32-unknown-unknown`.
2. **Memory safety**: All library crates enforce `#![forbid(unsafe_code)]`.
3. **Strict webhook compliance**: `POST` webhook deliveries must return `2xx` with an empty body (or `401` on invalid secret), avoiding non-empty `2xx` bodies that trigger automatic webhook deactivation on Koreanbots.
4. **English-first docs**: Primary code docs, README, and changelog are in English; Korean docs are maintained in [`README.ko.md`](README.ko.md).

## License

By contributing to `koreanbots-sdk-rs`, you agree that your contributions will be licensed under the **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE)).
