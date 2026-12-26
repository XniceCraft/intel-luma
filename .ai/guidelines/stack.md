# Tech Stack

- **Language**: Rust 1.95 or newer
- **UI**: `winsafe` with the `gui` feature (native Win32 controls, event-driven, retained mode)
- **Platform**: Windows only
- **Layout & fonts**: constants in `src/theme/`
- **Errors**: `thiserror` for typed errors in `lib/`, `anyhow` only in `main.rs`
- **Logging**: `tracing`
- **Package Manager**: cargo

Pin the `winsafe` version and don't upgrade it without permission. Enable another feature only with permission.

> [!NOTE] Modern control styling needs a Common Controls v6 application manifest. Check whether the project embeds one; if not, ask how to add it.

## Folder Structure

There is no server: `pages/` are screens shown inside the main window.

```text
Cargo.toml
clippy.toml
assets/
  fonts/
  icons/                # Embedded with `include_image!`
src/
  main.rs               # Entry: build the app, run_main
  app.rs                # Main window: owns pages and providers, handles navigation
  routes.rs             # Route enum and titles
  theme/                # Visual constants
    tokens.rs           # SINGLE source of truth: spacing, control sizes, window size, font
    apply.rs            # Creates and applies fonts
  pages/                # Screens, one file per route
    home.rs
    auth/
      sign_in.rs
      sign_up.rs
      sign_up/          # Page-local parts (≈ _components/)
        password_field.rs
    auth.rs
  components/
    ui/                 # Shadcn-style primitives: owned, editable, wrap WinSafe controls
    {group}/            # App-specific components grouped by type
    ui.rs
  hooks/                # Reusable helpers (background tasks, accelerators)
  lib/
    validators/         # Pure validation functions for forms
    utils.rs            # Formatting helpers
  providers/            # App-wide state owned by `App` (session, settings)
  types/                # Shared domain types
  actions.rs            # `Action` enum + command IDs
```

> [!NOTE] Non-UI business logic (storage, network, parsing) goes in `lib/` or a new top-level module such as `services/` only when asked. UI code stays thin.

> [!NOTE] Declare `lib/` inline in `main.rs` (`mod lib { pub mod validators; }`). A `src/lib.rs` file would make Cargo build a separate library crate.

> [!NOTE] This is a binary crate, so `tests/` can't import from it. Put tests in `#[cfg(test)]` modules inside `src/`.
