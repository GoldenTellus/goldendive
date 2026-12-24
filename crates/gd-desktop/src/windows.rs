#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Overlay,
    Draw,
    Confirm,
    Island,
    Hud,
    Output,
    Point,
    PermissionHelper,
    Dashboard,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelLevel {
    ScreenSaver,
    ScreenSaverMinusOne,
    Floating,
    Normal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharingMode {
    None,
    ReadOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPolicy {
    Never,
    WhenClicked,
    TypingOrApproval,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelSpec {
    pub kind: WindowKind,
    pub level: PanelLevel,
    pub nonactivating: bool,
    pub click_through: bool,
    pub key_policy: KeyPolicy,
    pub sharing: SharingMode,
}

/// Window specifications from ADR-0001. HUD/Output sharing remains PoC-pending in docs;
/// conservatively ReadOnly here (never None without explicit product decision).
pub fn spec_for(kind: WindowKind) -> PanelSpec {
    use KeyPolicy::*;
    use PanelLevel::*;
    let (level, nonactivating, click_through, key_policy, sharing) = match kind {
        WindowKind::Overlay => (ScreenSaver, true, true, TypingOrApproval, SharingMode::None),
        WindowKind::Draw => (ScreenSaverMinusOne, true, true, Never, SharingMode::None),
        WindowKind::Confirm => (Floating, true, false, WhenClicked, SharingMode::None),
        WindowKind::Island => (Floating, true, false, TypingOrApproval, SharingMode::None),
        WindowKind::Hud => (Floating, true, false, WhenClicked, SharingMode::ReadOnly),
        WindowKind::Output => (Floating, true, true, WhenClicked, SharingMode::ReadOnly),
        WindowKind::Point => (ScreenSaver, true, true, Never, SharingMode::None),
        WindowKind::PermissionHelper => (Floating, true, false, WhenClicked, SharingMode::None),
        WindowKind::Dashboard => (Normal, false, false, Always, SharingMode::ReadOnly),
        WindowKind::Settings => (Normal, false, false, Always, SharingMode::ReadOnly),
    };
    PanelSpec {
        kind,
        level,
        nonactivating,
        click_through,
        key_policy,
        sharing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlay_draw_point_are_hidden_and_click_through() {
        for kind in [WindowKind::Overlay, WindowKind::Draw, WindowKind::Point] {
            let s = spec_for(kind);
            assert_eq!(s.sharing, SharingMode::None);
            assert!(s.click_through);
            assert!(s.nonactivating);
        }
        assert_eq!(spec_for(WindowKind::Overlay).level, PanelLevel::ScreenSaver);
        assert_eq!(
            spec_for(WindowKind::Draw).level,
            PanelLevel::ScreenSaverMinusOne
        );
        assert_eq!(spec_for(WindowKind::Draw).key_policy, KeyPolicy::Never);
    }
    #[test]
    fn dashboard_settings_are_normal_and_key() {
        let s = spec_for(WindowKind::Settings);
        assert_eq!(s.level, PanelLevel::Normal);
        assert_eq!(s.key_policy, KeyPolicy::Always);
        assert!(!s.nonactivating);
    }
    #[test]
    fn island_confirm_are_floating_and_none_sharing() {
        let s = spec_for(WindowKind::Island);
        assert_eq!(s.level, PanelLevel::Floating);
        assert_eq!(s.sharing, SharingMode::None);
        assert_eq!(s.key_policy, KeyPolicy::TypingOrApproval);
        assert_eq!(spec_for(WindowKind::Confirm).sharing, SharingMode::None);
    }
}
