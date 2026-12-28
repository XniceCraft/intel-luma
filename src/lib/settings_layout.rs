use crate::{lib::rect::Rect, theme::tokens::settings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsHit {
    Minimize,
    Close,
    Toggle,
}

pub fn titlebar_rect() -> Rect {
    Rect {
        left: 0,
        top: 0,
        right: settings::WIDTH,
        bottom: settings::TITLEBAR_HEIGHT,
    }
}

pub fn close_button_rect() -> Rect {
    Rect {
        left: settings::WIDTH - settings::BUTTON_WIDTH,
        top: 0,
        right: settings::WIDTH,
        bottom: settings::TITLEBAR_HEIGHT,
    }
}

pub fn minimize_button_rect() -> Rect {
    let close = close_button_rect();
    Rect {
        left: close.left - settings::BUTTON_WIDTH,
        top: 0,
        right: close.left,
        bottom: settings::TITLEBAR_HEIGHT,
    }
}

pub fn login_card_rect() -> Rect {
    let left = settings::CONTENT_PADDING_X;
    let right = settings::WIDTH - settings::CONTENT_PADDING_X;
    Rect {
        left,
        top: settings::CARD_TOP,
        right,
        bottom: settings::CARD_TOP + settings::LOGIN_CARD_HEIGHT,
    }
}

pub fn app_card_rect() -> Rect {
    let login = login_card_rect();
    let top = login.bottom + settings::APP_CARD_GAP;
    Rect {
        left: login.left,
        top,
        right: login.right,
        bottom: top + settings::APP_CARD_HEIGHT,
    }
}

pub fn toggle_rect() -> Rect {
    let card = login_card_rect();
    let right = card.right - settings::CARD_PADDING_X;
    let top = card.top + (card.height() - settings::TOGGLE_HEIGHT) / 2;
    Rect {
        left: right - settings::TOGGLE_WIDTH,
        top,
        right,
        bottom: top + settings::TOGGLE_HEIGHT,
    }
}

pub fn toggle_knob_rect(enabled: bool) -> Rect {
    let toggle = toggle_rect();
    let left = if enabled {
        toggle.right - settings::TOGGLE_INSET - settings::TOGGLE_KNOB_SIZE
    } else {
        toggle.left + settings::TOGGLE_INSET
    };
    let top = toggle.top + settings::TOGGLE_INSET;
    Rect {
        left,
        top,
        right: left + settings::TOGGLE_KNOB_SIZE,
        bottom: top + settings::TOGGLE_KNOB_SIZE,
    }
}

pub fn hit_test(x: i32, y: i32) -> Option<SettingsHit> {
    let checks = [
        (close_button_rect(), SettingsHit::Close),
        (minimize_button_rect(), SettingsHit::Minimize),
        (toggle_rect(), SettingsHit::Toggle),
    ];
    checks
        .into_iter()
        .find_map(|(rect, hit)| rect.contains(x, y).then_some(hit))
}

pub fn is_in_titlebar_drag(x: i32, y: i32) -> bool {
    titlebar_rect().contains(x, y) && hit_test(x, y).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_align_to_content_padding() {
        let login = login_card_rect();
        let app = app_card_rect();

        assert_eq!(login.left, settings::CONTENT_PADDING_X);
        assert_eq!(login.right, settings::WIDTH - settings::CONTENT_PADDING_X);
        assert_eq!(login.height(), settings::LOGIN_CARD_HEIGHT);
        assert_eq!(app.left, login.left);
        assert_eq!(app.right, login.right);
        assert_eq!(app.top, login.bottom + settings::APP_CARD_GAP);
        assert_eq!(app.height(), settings::APP_CARD_HEIGHT);
    }

    #[test]
    fn titlebar_buttons_occupy_right_corner() {
        let close = close_button_rect();
        let minimize = minimize_button_rect();

        assert_eq!(close.right, settings::WIDTH);
        assert_eq!(close.left, settings::WIDTH - settings::BUTTON_WIDTH);
        assert_eq!(minimize.right, close.left);
        assert_eq!(minimize.bottom, settings::TITLEBAR_HEIGHT);
    }

    #[test]
    fn titlebar_drag_excludes_buttons() {
        let close = close_button_rect();
        let minimize = minimize_button_rect();

        assert!(is_in_titlebar_drag(0, 0));
        assert!(is_in_titlebar_drag(
            settings::WIDTH / 2,
            settings::TITLEBAR_HEIGHT - 1
        ));
        assert!(!is_in_titlebar_drag(close.left, 10));
        assert!(!is_in_titlebar_drag(minimize.left, 10));
        assert!(!is_in_titlebar_drag(10, settings::TITLEBAR_HEIGHT));
    }

    #[test]
    fn toggle_knob_moves_between_ends() {
        let toggle = toggle_rect();
        let on = toggle_knob_rect(true);
        let off = toggle_knob_rect(false);

        assert_eq!(on.right, toggle.right - settings::TOGGLE_INSET);
        assert_eq!(off.left, toggle.left + settings::TOGGLE_INSET);
        assert_eq!(on.top, toggle.top + settings::TOGGLE_INSET);
        assert_eq!(off.top, toggle.top + settings::TOGGLE_INSET);
    }

    #[test]
    fn hit_test_finds_controls_only() {
        let close = close_button_rect();
        let toggle = toggle_rect();

        assert_eq!(hit_test(close.left, close.top), Some(SettingsHit::Close));
        assert_eq!(hit_test(toggle.left, toggle.top), Some(SettingsHit::Toggle));
        assert_eq!(hit_test(settings::WIDTH / 2, settings::HEIGHT - 1), None);
    }
}
