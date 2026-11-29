# Security Policy

## Security Guarantees

- `#![forbid(unsafe_code)]` across all library crates.
- `AuthToken` validates against empty/newline values and redacts its `Debug` output as `AuthToken([REDACTED])`.
- Constant-time comparison (`constant_time_eq`) for incoming Koreanbots webhook `secret` headers.
- Pre-read `Content-Length` enforcement and streaming body limits (default `1 MiB` -> `413 Payload Too Large`) on webhook endpoints.
- Resource ID validation preventing path-traversal injections on REST endpoints and widget URL builders.

## Reporting a Vulnerability

Please report security issues privately through GitHub **Security Advisories** on this repository rather than opening a public issue.
