## Rules

**Do:**

- No code duplication (check stdlib, library, user components, and user own function)
- [!IMPORTANT] Run `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo check` after every implementation.
- [ALWAYS!] Read the official WinSafe docs before writing UI code ([winsafe-docs.md](.ai/guidelines/winsafe-docs.md))
- [ALWAYS!] Clasify the task and read relevant guidelines
- [ALWAYS!] Always use relevant skills (see [Skills](#skills))
- [ALWAYS!] Always use code-humanizer skills
- [ALWAYS!] Always ask user if prompts does not clear
- Prefer follow clippy best practice

**Don't:**

- [NEVER!] Write comments, except the code block not self described
- Guess a WinSafe or Win32 API from memory, or translate egui APIs by analogy
- Add crates or change features in `Cargo.toml` without permission
- Create other feature even it's related, it must be user asked
- Run the app `cargo run` (this includes profiling: print the commands and let the user run them)
- Use `unwrap()` / `expect()` outside tests and `main`

## Guidelines

| Topic                                                                  | File                                                    |
| ---------------------------------------------------------------------- | ------------------------------------------------------- |
| Module paths, naming, imports, app copy                                | [general.md](.ai/guidelines/general.md)                 |
| Tech stack & folder structure                                          | [stack.md](.ai/guidelines/stack.md)                     |
| Official docs & how to verify an API                                   | [winsafe-docs.md](.ai/guidelines/winsafe-docs.md)      |
| Rust (ownership, errors, async, state, logic outside the UI)           | [rust.md](.ai/guidelines/rust.md)                       |
| Frontend (pages, components, UI code, styling, routing, forms)         | [frontend.md](.ai/guidelines/frontend.md)               |
| Design tokens — single source of truth (layout and fonts)              | [frontend/tokens.md](.ai/guidelines/frontend/tokens.md) |
| Page & routing examples                                                | [frontend/page.md](.ai/guidelines/frontend/page.md)     |
| Forms & validation                                                     | [frontend/form.md](.ai/guidelines/frontend/form.md)     |

## Skills

There is no WinSafe skill. **The official docs replace it** (see [winsafe-docs.md](.ai/guidelines/winsafe-docs.md)). Keep using general Rust skills (`rust-skills`. `code-humanizer`).
