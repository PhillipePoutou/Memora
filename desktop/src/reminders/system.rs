//! Les notifications de chaque système. Aucun ne demande d'autorisation à Memora.
use super::Notifier;
use memora::domain::reminder::Permission;

const TITLE: &str = "Memora";

pub struct System;

/// `notify-rust` ne convient pas sans paquet d'application : il faudrait se faire passer
/// pour une autre application par une API abandonnée, ou fournir un `.app` (#56).
/// `osascript` est livré avec macOS. La notification porte le nom de l'Éditeur de script.
#[cfg(target_os = "macos")]
impl Notifier for System {
    fn permission(&self) -> Permission {
        // macOS ne le dit pas à `osascript`.
        Permission::Granted
    }

    fn send(&self, text: &str) -> Result<(), String> {
        // Le texte passe en argument : il n'est jamais lu comme du script.
        let output = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", "on run argv", "-e"])
            .arg(format!(
                "display notification (item 1 of argv) with title \"{TITLE}\""
            ))
            .args(["-e", "end run", text])
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
        }
    }

    fn about(&self) -> &'static str {
        "macOS les affiche au nom d’« Éditeur de script » et ne dit pas à Memora s’ils sont \
         autorisés. Si rien n’apparaît, vérifie Réglages Système, puis Notifications."
    }
}

/// Identifiant que l'installateur pose sur le raccourci du menu Démarrer
/// (`packaging/windows/memora.iss`) : Windows en tire le nom et l'icône.
#[cfg(windows)]
const OWN_ID: &str = "io.github.phillipepoutou.memora";

/// Lancé depuis les sources, Windows n'affiche une notification que sous un nom qu'il
/// connaît : celui de PowerShell.
#[cfg(windows)]
const POWERSHELL_ID: &str =
    "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe";

/// Memora vient-il de l'installateur ? Celui-ci pose son désinstallateur à côté.
#[cfg(windows)]
fn installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("unins000.exe").is_file())
}

#[cfg(windows)]
fn app_id() -> &'static str {
    if installed() { OWN_ID } else { POWERSHELL_ID }
}

/// Range la fenêtre avec le raccourci dans la barre des tâches.
#[cfg(windows)]
pub fn identify() {
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    if installed() {
        // Un refus ne change que le regroupement des icônes.
        // SAFETY: l'appel copie la chaîne, constante et terminée par un zéro.
        let _ = unsafe {
            SetCurrentProcessExplicitAppUserModelID(&windows::core::HSTRING::from(OWN_ID))
        };
    }
}

#[cfg(windows)]
impl Notifier for System {
    fn permission(&self) -> Permission {
        use windows::UI::Notifications::{NotificationSetting, ToastNotificationManager};
        let setting = ToastNotificationManager::CreateToastNotifierWithId(&app_id().into())
            .and_then(|notifier| notifier.Setting());
        // Illisible : essayer, l'envoi dira son échec.
        match setting {
            Ok(setting) if setting != NotificationSetting::Enabled => Permission::Denied,
            _ => Permission::Granted,
        }
    }

    fn send(&self, text: &str) -> Result<(), String> {
        notify_rust::Notification::new()
            .summary(TITLE)
            .body(text)
            .app_id(app_id())
            .show()
            .map(drop)
            .map_err(|e| e.to_string())
    }

    fn about(&self) -> &'static str {
        if installed() {
            "Windows les affiche au nom de « Memora »."
        } else {
            "Windows les affiche au nom de « Windows PowerShell »."
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
impl Notifier for System {
    fn permission(&self) -> Permission {
        Permission::Granted
    }

    fn send(&self, text: &str) -> Result<(), String> {
        notify_rust::Notification::new()
            .appname(TITLE)
            .summary(TITLE)
            .body(text)
            // Nom et icône du paquet installé (`memora.desktop`).
            .icon("memora")
            .hint(notify_rust::Hint::DesktopEntry("memora".into()))
            .show()
            .map(drop)
            .map_err(|e| e.to_string())
    }

    fn about(&self) -> &'static str {
        "Ton bureau les affiche, s’il sait montrer des notifications."
    }
}
