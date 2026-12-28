use winsafe::co;

pub const SETTINGS_MENU_ID: u16 = 1001;
pub const EXIT_MENU_ID: u16 = 1002;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    TogglePopup,
    ShowContextMenu,
}

pub fn classify_tray_event(lparam: isize) -> Option<TrayAction> {
    let event = u32::from(low_word(&lparam.to_le_bytes()));
    if event == co::WM::LBUTTONUP.raw() {
        Some(TrayAction::TogglePopup)
    } else if event == co::WM::RBUTTONUP.raw() {
        Some(TrayAction::ShowContextMenu)
    } else {
        None
    }
}

pub fn is_settings_command(wparam: usize) -> bool {
    low_word(&wparam.to_le_bytes()) == SETTINGS_MENU_ID
}

pub fn is_exit_command(wparam: usize) -> bool {
    low_word(&wparam.to_le_bytes()) == EXIT_MENU_ID
}

pub fn is_power_setting_change(wparam: usize) -> bool {
    event_code(wparam).is_some_and(|event| event == co::PBT::POWERSETTINGCHANGE.raw())
}

pub fn power_event_requires_reapply(wparam: usize, console_display_on: bool) -> bool {
    event_code(wparam).is_some_and(|event| {
        event == co::PBT::APMRESUMEAUTOMATIC.raw()
            || event == co::PBT::APMRESUMESUSPEND.raw()
            || event == co::PBT::APMPOWERSTATUSCHANGE.raw()
            || (event == co::PBT::POWERSETTINGCHANGE.raw() && console_display_on)
    })
}

fn event_code(wparam: usize) -> Option<u32> {
    u32::try_from(wparam).ok()
}

fn low_word(bytes: &[u8]) -> u16 {
    let b0 = bytes.first().copied().unwrap_or_default();
    let b1 = bytes.get(1).copied().unwrap_or_default();
    u16::from_le_bytes([b0, b1])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tray_lparam(event: co::WM, high_word: u16) -> isize {
        let raw = u32::from(high_word) << 16 | event.raw();
        isize::try_from(raw).unwrap()
    }

    fn pbt_wparam(event: co::PBT) -> usize {
        usize::try_from(event.raw()).unwrap()
    }

    #[test]
    fn maps_left_tray_click_to_toggle() {
        let lparam = tray_lparam(co::WM::LBUTTONUP, 0);

        assert_eq!(classify_tray_event(lparam), Some(TrayAction::TogglePopup));
    }

    #[test]
    fn maps_right_tray_click_to_context_menu() {
        let lparam = tray_lparam(co::WM::RBUTTONUP, 0);

        assert_eq!(
            classify_tray_event(lparam),
            Some(TrayAction::ShowContextMenu)
        );
    }

    #[test]
    fn ignores_unrelated_tray_events() {
        let hover = tray_lparam(co::WM::MOUSEMOVE, 0);
        let double_click = tray_lparam(co::WM::LBUTTONDBLCLK, 0);

        assert_eq!(classify_tray_event(hover), None);
        assert_eq!(classify_tray_event(double_click), None);
    }

    #[test]
    fn uses_only_low_word_of_tray_lparam() {
        let lparam = tray_lparam(co::WM::LBUTTONUP, 0x1234);

        assert_eq!(classify_tray_event(lparam), Some(TrayAction::TogglePopup));
    }

    #[test]
    fn matches_settings_command_in_low_word() {
        let wparam = usize::try_from((1u32 << 16) | u32::from(SETTINGS_MENU_ID)).unwrap();

        assert!(is_settings_command(wparam));
        assert!(!is_settings_command(usize::from(SETTINGS_MENU_ID - 1)));
    }

    #[test]
    fn matches_exit_command_in_low_word() {
        let wparam = usize::try_from((1u32 << 16) | u32::from(EXIT_MENU_ID)).unwrap();

        assert!(is_exit_command(wparam));
        assert!(!is_exit_command(usize::from(EXIT_MENU_ID - 1)));
    }

    #[test]
    fn reapplys_brightness_on_resume_and_power_status_events() {
        assert!(power_event_requires_reapply(
            pbt_wparam(co::PBT::APMRESUMEAUTOMATIC),
            false
        ));
        assert!(power_event_requires_reapply(
            pbt_wparam(co::PBT::APMRESUMESUSPEND),
            false
        ));
        assert!(power_event_requires_reapply(
            pbt_wparam(co::PBT::APMPOWERSTATUSCHANGE),
            false
        ));
    }

    #[test]
    fn reapplys_brightness_when_console_display_setting_turns_on() {
        let wparam = pbt_wparam(co::PBT::POWERSETTINGCHANGE);

        assert!(is_power_setting_change(wparam));
        assert!(power_event_requires_reapply(wparam, true));
        assert!(!power_event_requires_reapply(wparam, false));
    }

    #[test]
    fn ignores_suspend_and_unrelated_power_events() {
        assert!(!power_event_requires_reapply(
            pbt_wparam(co::PBT::APMSUSPEND),
            true
        ));
        assert!(!power_event_requires_reapply(0x9999, true));
        assert!(!is_power_setting_change(pbt_wparam(
            co::PBT::APMRESUMEAUTOMATIC
        )));
    }
}
