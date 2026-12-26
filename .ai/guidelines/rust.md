# Rust Guidelines

Rules:

- Use `rust-skills`
- Read [winsafe-docs.md](winsafe-docs.md) for any code that touches the UI

## A. Ownership & State

- Borrow in function parameters (`&str`, `&[T]`, `&Path`); own in struct fields.
- Controls live as long as their window. Store the handles in the page struct; never create controls inside an event handler unless the docs show it is safe.
- Event closures are `'static`: clone the struct (or the handles it needs) into each closure.
- Shared mutable UI state is `Rc<RefCell<_>>`. Release every borrow **before** calling a control method: a Win32 call can fire another event on the same thread and panic on a second borrow.
- State that a worker's result must update is `Arc<Mutex<_>>` (`run_ui_thread` closures must be `Send`). Never hold the lock across a UI call.
- `App` owns pages and providers. Pages report navigation through a callback or `Action`, not by holding `App`.

## B. Errors

- Library-style modules (`lib/`, `providers/`): `thiserror` enum per module, `Result<T, ModuleError>`.
- `main.rs` only: `anyhow::Result` (`winsafe::AnyResult` is fine if it covers everything).
- Never `unwrap()`/`expect()` outside tests and `main`. Use `?`, or `let Some(x) = … else { return }` in UI code.
- Errors surfaced to users are shown as a message in the UI, never the `Display` of internals.
- Expected failure → `Result`. Bug → `panic!`/`debug_assert!`. See `m06-error-handling`.

## C. Types

- Newtype for IDs and units (`UserId(Uuid)`), not bare primitives.
- Enums over `bool` pairs and stringly-typed state.
- Make invalid states unrepresentable (`m05-type-driven`).
- Derive order: `Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize`.

## D. Threads

- Never block in an event closure: no slow IO, `sleep`, `recv()`, `join()` or `block_on`.
- Run slow work on a thread and update controls only through `run_ui_thread`. It blocks the worker until the UI has run the closure, so the UI thread must never wait on that worker.
- Handle worker failure so the UI doesn't stay busy forever.
- Check the thread method names and bounds in the docs for your version.
- Don't add `tokio` unless a crate needs it and it was approved.

## E. Lints

`Cargo.toml`:

```toml
[lints.rust]
unsafe_code = "forbid"

[lints.clippy]
all = { level = "warn", priority = -1 }
pedantic = { level = "warn", priority = -1 }
unwrap_used = "deny"
expect_used = "deny"
dbg_macro = "deny"
todo = "deny"
module_name_repetitions = "allow"
missing_errors_doc = "allow"
missing_panics_doc = "allow"
must_use_candidate = "allow"
```

`clippy.toml` (without it, the two `deny` lints also fire inside tests):

```toml
allow-unwrap-in-tests = true
allow-expect-in-tests = true
```

- `unsafe_code = "forbid"` stays. If a Win32 call is `unsafe` in WinSafe (some message sends are), stop and ask.
- `#[allow(...)]` needs approval, and must be as narrow as possible.

## F. Testing

- Unit tests: `#[cfg(test)] mod tests` at the bottom of the file, logic only (validators, formatting, state transitions).
- There is no UI test harness here. Keep logic out of event closures so it can be tested, and list manual UI checks for the user.
- Test names describe behavior: `rejects_short_password`, not `test1`.
