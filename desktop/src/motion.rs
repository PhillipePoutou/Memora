//! Réglage système de réduction des animations, lu au lancement. L'écran Affichage le
//! remplace jusqu'à la fermeture. Sous Linux, il n'est pas lu.

#[cfg(target_os = "macos")]
pub fn reduced_by_system() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

#[cfg(windows)]
pub fn reduced_by_system() -> bool {
    use windows::{
        Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW},
        core::BOOL,
    };
    let mut animated = BOOL(1);
    // SAFETY : ce paramètre attend un `BOOL`, qui vit jusqu'au retour de l'appel.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animated).cast()),
            Default::default(),
        )
    };
    read.is_ok() && !animated.as_bool()
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn reduced_by_system() -> bool {
    false
}
