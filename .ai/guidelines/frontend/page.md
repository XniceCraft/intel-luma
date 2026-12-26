# Page & Routing

Shapes only. Take signatures from the docs for your version ([winsafe-docs.md](../winsafe-docs.md)).

## Window basics

Adapted from the official crate example, not compiled here:

```rust
#![windows_subsystem = "windows"]

use winsafe::{self as w, gui, prelude::*};

#[derive(Clone)]
struct App {
    wnd: gui::WindowMain,
    btn_hello: gui::Button,
}

impl App {
    fn new() -> Self {
        let wnd = gui::WindowMain::new(gui::WindowMainOpts {
            title: "My app",
            size: gui::dpi(300, 150),
            ..Default::default()
        });
        let btn_hello = gui::Button::new(
            &wnd,
            gui::ButtonOpts {
                text: "&Hello",
                position: gui::dpi(20, 20),
                ..Default::default()
            },
        );
        let app = Self { wnd, btn_hello };
        app.events();
        app
    }

    fn events(&self) {
        let wnd = self.wnd.clone();
        self.btn_hello.on().bn_clicked(move || {
            wnd.hwnd().SetWindowText("Hello")?;
            Ok(())
        });
    }
}
```

`main` calls `App::new().wnd.run_main(None)` and reports the error. Replace the literal values with tokens.

## Pages

1. Each page is a `gui::WindowControl` child of the main window, filling the client area
2. `App::new` creates every page, then registers events
3. Navigation shows one page, hides the rest and updates the title
4. A page receives providers as arguments to `new`
