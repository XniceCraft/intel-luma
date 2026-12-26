# Frontend Guidelines

## A. Layout & Controls

- Use native controls. Check `gui/index.html` before building anything custom
- Controls have explicit position and size, wrapped in `gui::dpi()` / `dpi_x()` / `dpi_y()`
- Set resize behavior (`gui::Horz`, `gui::Vert`) on every control that should move or stretch
- Creation order sets tab order: create top to bottom, left to right
- Every input has a `Label` created just before it

## B. Rust & UI code

- A page is a struct holding a `gui::WindowControl` and its child controls, with `new(parent)` and `events()`
- Register all events before the window is created, never from inside another event
- Event closures return `w::AnyResult<_>`; propagate with `?`
- Keep closures short: call a method, and keep logic in `lib/`
- Never write once-used variable
- Public items only where another module needs them (`pub(crate)` by default)

## C. Styling

- Use system colors and fonts so high contrast and user settings keep working
- No raw positions, sizes or colors in `pages/` and `components/`; see `frontend/tokens.md`
- Native controls have limited theming. Dark mode, custom colors or owner-draw need approval first

## D. Components (`components/ui/`)

- One file per component, wrapping a WinSafe control
- Wrap only when it adds behavior (for example a labeled field with an error)
- Variants are enums
- `components/{group}/`: app-specific compositions

## E. Pages & Local Parts

- One file per route; path matches the `Route` variant exactly (`Route::AuthSignUp` ↔ `pages/auth/sign_up.rs`)
- Page-local parts: `pages/{route}/{name}.rs` (≈ `_components/`), declared in `pages/{route}.rs`
- Group by subfolder if more than one domain
- Pages hold no business logic
- Page struct is named `{Route}Page`; create all pages once at startup and show or hide them on navigation
- See `frontend/page.md`

## F. State & Providers

- Shared state is a plain struct in `providers/`, owned by `App`
- Typed state only, no `HashMap<String, Value>` blobs
- Nothing redraws from state automatically: after changing it, update the affected controls (one `refresh()` method per page)

## G. Routing, Actions & Window

- Routes are the `Route` enum in `routes.rs`; route params are typed fields
- Navigation goes through one function in `app.rs`, which shows the page, hides the others and sets the title from `Route::title()`
- Shortcuts use an accelerator table; command IDs are declared in `actions.rs`

## H. Forms & Validation

- Validators are pure functions in `lib/validators/{domain}.rs` returning `Result<T, ValidationErrors>`
- Submit: read controls → validate → show per-field errors → on success call the provider
- See `frontend/form.md`

## I. Dialogs & Notifications

- Custom dialogs: `gui::WindowModal`. Simple messages and confirmations: the system task dialog or message box (check docs)
- Confirm destructive actions, or make them undoable
- Show results inline or in a `gui::StatusBar`
