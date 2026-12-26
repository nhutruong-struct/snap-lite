//! Light or dark: as the system is, or as the user prefers. What floats over the screen is always dark, see
//! [`bar`](crate::bar).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub const ALL: [ThemeChoice; 3] = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];

    pub fn is_dark(self, system_is_dark: bool) -> bool {
        self == ThemeChoice::Dark || (self == ThemeChoice::System && system_is_dark)
    }

    pub fn palette(self, system_is_dark: bool) -> &'static Palette {
        if self.is_dark(system_is_dark) { &Palette::DARK } else { &Palette::LIGHT }
    }
}

/// Colours of the settings window, as 0xAARRGGBB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub page: u32,
    pub side: u32,
    pub card: u32,
    pub border: u32,
    pub field: u32,
    pub field_border: u32,
    pub text: u32,
    pub text_dim: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub on_accent: u32,
    pub hover: u32,
    pub track: u32,
    pub switch_off: u32,
}

impl Palette {
    pub const LIGHT: Palette = Palette {
        page: 0xFFF6_F7F9,
        side: 0xFFEC_EEF2,
        card: 0xFFFF_FFFF,
        border: 0xFFE2_E5EA,
        field: 0xFFFF_FFFF,
        field_border: 0xFFCD_D2DA,
        text: 0xFF1B_1E24,
        text_dim: 0xFF60_6A78,
        accent: 0xFF0B_857A,
        accent_hover: 0xFF0A_766C,
        on_accent: 0xFFFF_FFFF,
        hover: 0xFFE0_E3E9,
        track: 0xFFEC_EEF2,
        switch_off: 0xFF8A_93A0,
    };
    pub const DARK: Palette = Palette {
        page: 0xFF1E_2128,
        side: 0xFF18_1A20,
        card: 0xFF28_2C35,
        border: 0xFF36_3B46,
        field: 0xFF1E_2128,
        field_border: 0xFF4A_515E,
        text: 0xFFF1_F4F8,
        text_dim: 0xFFA3_ACB9,
        accent: 0xFF14_B8A6,
        accent_hover: 0xFF22_CDBA,
        on_accent: 0xFF07_211E,
        hover: 0xFF2E_333D,
        track: 0xFF1E_2128,
        switch_off: 0xFF7A_8492,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_decides_only_when_the_user_has_not() {
        assert!(ThemeChoice::System.is_dark(true) && !ThemeChoice::System.is_dark(false));
        assert_eq!(ThemeChoice::Dark.palette(false), &Palette::DARK);
        assert_eq!(ThemeChoice::Light.palette(true), &Palette::LIGHT);
    }
}
