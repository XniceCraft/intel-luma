# WinSafe Official Docs

WinSafe is pre-1.0, so names and signatures change between releases. Your memory of it is not a source.

## Sources, in order

1. Docs for the **exact version in `Cargo.lock`**: `https://docs.rs/winsafe/<version>/winsafe/`
2. The crate source for that version (`~/.cargo/registry/src/*/winsafe-<version>/`)
3. Examples: <https://github.com/rodrigocfd/winsafe-examples> (may target another version)
4. Win32 behavior, messages and styles: <https://learn.microsoft.com/en-us/windows/win32/>

The master docs (<https://rodrigocfd.github.io/winsafe/winsafe/>) describe unreleased code. Don't copy from them without checking item 1: for example, thread helper names differ between versions.

## Where to look

| Need                       | Page under `winsafe/`                                      |
| -------------------------- | ---------------------------------------------------------- |
| Windows and controls       | `gui/index.html`                                           |
| Events of a control        | `prelude/trait.GuiEvents<Control>.html`                    |
| Window events (`WM_*`)     | `prelude/trait.GuiEventsWindow.html`                       |
| Threads                    | `prelude/trait.GuiParent.html` (older: `GuiThread`)        |
| Constants and styles       | `co/index.html`                                            |
| Raw messages               | `msg/index.html`                                           |
| Required Cargo feature     | Shown on each item's page                                  |

## Rules

- Before using a type or method for the first time in a task, open its page
- Say which pages you used in your answer
- If you can't reach the docs or find the item, say so and ask. Never invent it
