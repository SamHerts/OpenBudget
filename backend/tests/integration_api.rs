//! Single compiled binary entry point for all HomeBudget HTTP & DB integration tests.
//!
//! # Architecture
//!
//! All domain test modules live under `tests/integration/` and share `tests/common/mod.rs`
//! inside this single integration test crate. Keeping one top-level file under `tests/`
//! avoids linking multiple large test binaries while keeping each domain module small and
//! focused.
//!
//! # Test isolation & helpers
//!
//! - Every test creates its own [`common::TestApp`] backed by a fresh `TempDir` SQLite
//!   database with all embedded migrations and starter seeds applied — tests share zero
//!   mutable state and run safely in parallel.
//! - Non-auth tests call [`common::setup_authenticated_app`], which inserts a user row and
//!   real session directly into SQLite (bypassing debug-mode Argon2 hashing for ~4–5× faster
//!   execution) while still exercising the real `AuthUser` cookie extractor on every request.
//! - Auth-specific tests call [`common::setup_app`] and hit `/api/v1/auth/setup` so real
//!   Argon2 password hashing and `Set-Cookie` headers remain covered end to end.
//! - Typed JSON/raw request methods (`get_json`, `post_json`, `patch_json`, `put_json`,
//!   `delete_json`, `get_raw`, `post_raw`) and fixture builders (`seed_account`, `seed_tx`,
//!   `category_id`) live in [`common`].
//!
//! # Running targeted suites
//!
//! ```bash
//! cargo test --test integration_api              # all integration tests
//! cargo test --test integration_api bills        # single domain module
//! cargo test --test integration_api -- --test-threads=4
//! ```
//!
//! # Adding a new test module
//!
//! Create `backend/tests/integration/<domain>.rs`, add `mod <domain>;` to
//! `backend/tests/integration/mod.rs`, and import helpers via `use crate::common::*;`.

mod common;
mod integration;
