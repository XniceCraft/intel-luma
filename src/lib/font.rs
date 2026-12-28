use winsafe::{self as w, co};

use crate::theme::tokens::typography;

pub fn create_font(size: i32, weight: i32) -> w::SysResult<w::guard::DeleteObjectGuard<w::HFONT>> {
    w::HFONT::CreateFont(
        w::SIZE::with(0, -size),
        0,
        0,
        font_weight(weight),
        false,
        false,
        false,
        co::CHARSET::DEFAULT,
        co::OUT_PRECIS::TT,
        co::CLIP::DEFAULT_PRECIS,
        co::QUALITY::ANTIALIASED,
        co::PITCH::DEFAULT,
        font_face(weight),
    )
}

const fn font_face(weight: i32) -> &'static str {
    match weight {
        500.. => typography::FONT_FAMILY_MEDIUM,
        _ => typography::FONT_FAMILY,
    }
}

const fn font_weight(weight: i32) -> co::FW {
    match weight {
        700.. => co::FW::BOLD,
        600..=699 => co::FW::SEMIBOLD,
        500..=599 => co::FW::MEDIUM,
        300..=499 => co::FW::NORMAL,
        ..=299 => co::FW::LIGHT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_geist_faces_by_weight() {
        assert_eq!(
            font_face(typography::TITLE_WEIGHT),
            typography::FONT_FAMILY_MEDIUM
        );
        assert_eq!(
            font_face(typography::PERCENT_WEIGHT),
            typography::FONT_FAMILY
        );
    }
}
