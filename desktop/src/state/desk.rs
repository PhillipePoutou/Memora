//! La sauvegarde en cours et son résultat. Ils sont tenus ici, et non par l'écran : le
//! quitter n'abandonne ni ne perd rien.
use super::{AppState, Loaded, Notice};
use crate::{
    labels, paths,
    session::backup::{self, BackupError},
};
use gpui::{Context, PathPromptOptions, SharedString, Task};
use memora::domain::{
    backup::{OnDuplicate, PictureWeight, Pictures, Preview, Summary},
    profile::ProfileSummary,
};
use std::{fs::File, path::PathBuf};

/// Travail en cours hors du fil d'affichage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    Export,
    Read,
    Restore,
}

/// Ce que l'élève a lancé, du dialogue jusqu'au résultat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Save,
    Open,
}

#[derive(Default)]
pub struct Desk {
    asked: Option<Asked>,
    working: Option<Work>,
    /// Dialogue ouvert ou travail en cours : rien d'autre ne se lance.
    pending: Option<Task<()>>,
    weighing: Option<Task<()>>,
    weight: Option<Loaded<PictureWeight>>,
    with_pictures: bool,
    exported: Option<Loaded<(PathBuf, Summary)>>,
    /// Archive lue, pas encore restaurée.
    found: Option<(File, Preview)>,
    confirming: bool,
    restored: Option<Loaded<ProfileSummary>>,
}

impl Desk {
    pub fn working(&self) -> Option<Work> {
        self.working
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn asked(&self) -> Option<Asked> {
        self.asked.filter(|_| self.busy())
    }

    /// Vrai pendant qu'une écriture figerait la fenêtre avant d'échouer.
    pub fn blocks_writes(&self) -> bool {
        matches!(self.working, Some(Work::Export | Work::Restore))
    }

    pub fn weight(&self) -> Option<&Loaded<PictureWeight>> {
        self.weight.as_ref()
    }

    pub fn with_pictures(&self) -> bool {
        self.with_pictures
    }

    pub fn exported(&self) -> Option<&Loaded<(PathBuf, Summary)>> {
        self.exported.as_ref()
    }

    pub fn found(&self) -> Option<&Preview> {
        self.found.as_ref().map(|(_, preview)| preview)
    }

    pub fn confirming(&self) -> bool {
        self.confirming
    }

    pub fn restored(&self) -> Option<&Loaded<ProfileSummary>> {
        self.restored.as_ref()
    }
}

impl AppState {
    pub fn desk(&self) -> &Desk {
        &self.desk
    }

    /// Ce qu'affichait un profil ne passe pas au suivant. Un travail lancé, comme le choix
    /// d'une sauvegarde à lire, continue. Un enregistrement dont le nom n'est pas encore
    /// choisi est abandonné, et cela se dit.
    pub fn clear_desk(&mut self) {
        let left = std::mem::take(&mut self.desk);
        if left.working.is_some() || left.asked() == Some(Asked::Open) {
            self.desk.working = left.working;
            self.desk.asked = left.asked;
            self.desk.pending = left.pending;
        } else if left.busy() {
            self.notice = Some(Notice::bad(
                "Le profil a changé : aucune sauvegarde n’a été enregistrée.",
            ));
        }
    }

    pub fn weigh_pictures(&mut self, cx: &mut Context<Self>) {
        let owner = self.profile().map(|p| p.id.clone());
        let (Some(folder), Some(owner)) = (self.folder.clone(), owner) else {
            return;
        };
        if self.desk.working.is_some() {
            return;
        }
        self.desk.weighing = Some(cx.spawn(async move |this, cx| {
            let weight = cx
                .background_executor()
                .spawn(async move { backup::weigh(&folder, &owner) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.desk.weight = Some(weight.map_err(|error| reason(&error)));
                cx.notify();
            });
        }));
    }

    pub fn include_pictures(&mut self, included: bool, cx: &mut Context<Self>) {
        // Le choix d'un export lancé est déjà fait : la case continue de le montrer.
        if self.desk.busy() {
            return;
        }
        self.desk.with_pictures = included;
        cx.notify();
    }

    pub fn export_backup(&mut self, cx: &mut Context<Self>) {
        let Ok(session) = &self.session else { return };
        let owner = session.current().map(|p| p.id.clone());
        let (Some(folder), Some(owner)) = (self.folder.clone(), owner) else {
            return;
        };
        if self.desk.busy() {
            return;
        }
        let now = session.instant();
        let pictures = if self.desk.with_pictures {
            Pictures::Included
        } else {
            Pictures::Omitted
        };
        let home = paths::home_dir().unwrap_or_default();
        // Le nom que donne le cœur, sans celui de l'élève.
        let chosen = cx.prompt_for_new_path(&home, Some(&format!("memora-{now}.memora")));
        self.desk.asked = Some(Asked::Save);
        self.desk.pending = Some(cx.spawn(async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(path)) => Ok(path),
                Ok(Err(cause)) => Err(format!("Le sélecteur de fichiers a échoué : {cause}")),
                Err(_) => Ok(None),
            };
            let path = match path {
                Ok(Some(path)) => path,
                other => {
                    let _ = this.update(cx, |this, cx| {
                        this.desk.pending = None;
                        if let Err(cause) = other {
                            this.notice = Some(Notice::bad(cause));
                        }
                        cx.notify();
                    });
                    return;
                }
            };
            if this
                .update(cx, |this, cx| {
                    this.desk.exported = None;
                    this.start(Work::Export, cx);
                })
                .is_err()
            {
                return;
            }
            let target = path.clone();
            let written = cx
                .background_executor()
                .spawn(async move { backup::export(&folder, &owner, now, pictures, &target) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let outcome = match written {
                    Ok(summary) => {
                        let text = format!("Sauvegarde enregistrée : {}", path.display());
                        this.finish(Some((text.into(), true)), cx);
                        Ok((path, summary))
                    }
                    Err(error) => {
                        let text: SharedString =
                            format!("{} La sauvegarde n’a pas été enregistrée.", reason(&error))
                                .into();
                        this.finish(Some((text.clone(), false)), cx);
                        Err(text)
                    }
                };
                this.desk.exported = Some(outcome);
            });
        }));
        cx.notify();
    }

    pub fn choose_archive(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        if self.desk.busy() {
            return;
        }
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Lire cette sauvegarde".into()),
        });
        self.desk.asked = Some(Asked::Open);
        self.desk.pending = Some(cx.spawn(async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
                Ok(Err(cause)) => Err(format!("Le sélecteur de fichiers a échoué : {cause}")),
                Err(_) => Ok(None),
            };
            let path = match path {
                Ok(Some(path)) => path,
                other => {
                    let _ = this.update(cx, |this, cx| {
                        this.desk.pending = None;
                        if let Err(cause) = other {
                            this.notice = Some(Notice::bad(cause));
                        }
                        cx.notify();
                    });
                    return;
                }
            };
            if this
                .update(cx, |this, cx| {
                    this.desk.found = None;
                    this.desk.restored = None;
                    this.desk.confirming = false;
                    this.start(Work::Read, cx);
                })
                .is_err()
            {
                return;
            }
            let read = cx
                .background_executor()
                .spawn(async move { backup::inspect(&folder, &path) })
                .await;
            let _ = this.update(cx, |this, cx| match read {
                Ok(found) => {
                    this.desk.found = Some(found);
                    this.finish(None, cx);
                }
                Err(error) => this.fail_restore(&error, cx),
            });
        }));
        cx.notify();
    }

    pub fn ask_to_keep_both(&mut self, asked: bool, cx: &mut Context<Self>) {
        self.desk.confirming = asked;
        cx.notify();
    }

    pub fn discard_archive(&mut self, cx: &mut Context<Self>) {
        if self.desk.busy() {
            return;
        }
        self.desk.found = None;
        self.desk.confirming = false;
        self.desk.restored = None;
        cx.notify();
    }

    /// `KeepBoth` seulement quand l'élève a confirmé, après avoir vu les doublons.
    pub fn restore_archive(&mut self, choice: OnDuplicate, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        if self.desk.busy() {
            return;
        }
        let Some((mut file, preview)) = self.desk.found.take() else {
            return;
        };
        self.desk.confirming = false;
        self.desk.asked = None;
        self.desk.restored = None;
        self.start(Work::Restore, cx);
        self.desk.pending = Some(cx.spawn(async move |this, cx| {
            let (file, restored) = cx
                .background_executor()
                .spawn(async move {
                    let restored = backup::restore(&folder, &mut file, choice);
                    (file, restored)
                })
                .await;
            let _ = this.update(cx, |this, cx| match restored {
                Ok(profile) => {
                    if let Ok(session) = &mut this.session {
                        // La liste des profils s'est allongée.
                        let _ = session.refresh();
                    }
                    let text = format!(
                        "Profil « {} » restauré. Le profil ouvert n’a pas changé.",
                        profile.name
                    );
                    this.desk.restored = Some(Ok(profile));
                    this.finish(Some((text.into(), true)), cx);
                }
                // Un profil ressemblant est apparu depuis la lecture : le montrer.
                Err(BackupError::Duplicates(preview)) => {
                    this.desk.found = Some((file, *preview));
                    let text = "Un profil ressemblant existe. Rien n’a été modifié.";
                    this.finish(Some((text.into(), false)), cx);
                }
                Err(error) => {
                    // Passager, comme une base occupée : l'aperçu reste pour réessayer.
                    if matches!(error, BackupError::Storage(_)) {
                        this.desk.found = Some((file, preview));
                    }
                    this.fail_restore(&error, cx);
                }
            });
        }));
        cx.notify();
    }

    fn start(&mut self, work: Work, cx: &mut Context<Self>) {
        self.desk.working = Some(work);
        self.notice = None;
        cx.notify();
    }

    fn finish(&mut self, message: Option<(SharedString, bool)>, cx: &mut Context<Self>) {
        self.desk.working = None;
        self.desk.pending = None;
        if let Some((text, good)) = message {
            self.notice = Some(Notice { text, good });
        }
        self.revision += 1;
        cx.notify();
    }

    fn fail_restore(&mut self, error: &BackupError, cx: &mut Context<Self>) {
        let text: SharedString =
            format!("{} Rien n’a été modifié sur cet appareil.", reason(error)).into();
        self.desk.restored = Some(Err(text.clone()));
        self.finish(Some((text, false)), cx);
    }
}

/// Ce qu'un échec de sauvegarde se dit à l'élève, en une phrase. Jamais un chemin.
fn reason(error: &BackupError) -> SharedString {
    use std::io::ErrorKind as Kind;
    const FULL: &str = "Il n’y a plus assez de place.";
    match error {
        BackupError::Refused(cause) => labels::sentence(&cause.to_string()).into(),
        // Il nomme l'élément à raccourcir.
        BackupError::TooLong(cause) => labels::sentence(&cause.to_string()).into(),
        BackupError::NotFound => "Ce profil n’existe plus.".into(),
        BackupError::Duplicates(_) => "Un profil ressemblant existe déjà.".into(),
        BackupError::File(kind) => match kind {
            Kind::AlreadyExists => {
                "Un fichier porte déjà ce nom. Memora n’en remplace jamais : choisis un autre nom."
            }
            Kind::StorageFull | Kind::QuotaExceeded | Kind::FileTooLarge => FULL,
            Kind::PermissionDenied | Kind::ReadOnlyFilesystem => {
                "Memora n’a pas le droit d’utiliser ce fichier ou ce dossier."
            }
            Kind::NotFound => "Ce fichier ou ce dossier n’existe plus.",
            Kind::InvalidInput => "Ce n’est pas un fichier ordinaire.",
            _ => "Le fichier n’est pas accessible.",
        }
        .into(),
        BackupError::Storage(cause) if cause.is_disk_full() => FULL.into(),
        BackupError::Storage(cause) => format!(
            "Memora n’a pas pu lire ou enregistrer tes données. Détail technique : {}",
            labels::sentence(&cause.to_string())
        )
        .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use memora::domain::backup::{Item, Oversized};
    use std::io::ErrorKind;

    #[test]
    fn a_full_disk_and_a_taken_name_are_said_plainly() {
        let said = |kind| reason(&BackupError::File(kind));
        assert_eq!(
            said(ErrorKind::StorageFull),
            "Il n’y a plus assez de place."
        );
        assert!(said(ErrorKind::AlreadyExists).contains("n’en remplace jamais"));
        assert!(said(ErrorKind::PermissionDenied).contains("pas le droit"));
    }

    #[test]
    fn a_text_too_long_names_what_to_shorten() {
        let cause = Oversized {
            item: Item::Sheet,
            label: "La cellule".into(),
        };
        assert!(reason(&BackupError::TooLong(cause)).contains("la fiche « La cellule »"));
    }
}
