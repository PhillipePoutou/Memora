//! Opérations offertes aux clients Swift et Kotlin.
use crate::{dto::*, error::MemoraError, worker::Worker};
use memora::{
    domain::{
        course::{ChapterId, NotionId},
        cycle::CycleId,
        engine::Score,
        new_course::RequestKey,
        profile::ProfileId,
        review::ReviewId,
        subject::SubjectId,
    },
    storage::Store,
    usecases::{
        courses, group, new_course, planning,
        profiles::{self, Profiles},
        review, subjects,
    },
};

type Result<T> = std::result::Result<T, MemoraError>;

/// Version du contrat de cette bibliothèque : version de la crate, puis empreinte.
#[uniffi::export]
pub fn contract_version() -> String {
    env!("MEMORA_CONTRACT").to_owned()
}

/// Une base ouverte. À garder pendant toute la vie de l'application.
///
/// Les opérations s'exécutent une à une, dans l'ordre des appels, sur un fil propre à
/// la base. Les instants `now_utc` sont en secondes Unix : le cœur en déduit le jour
/// civil du profil.
#[derive(uniffi::Object)]
pub struct Memora(Worker);

fn all<A, B: From<A>>(values: Vec<A>) -> Vec<B> {
    values.into_iter().map(Into::into).collect()
}

impl Memora {
    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Store) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        self.0.run(work).await
    }
}

#[uniffi::export]
impl Memora {
    /// Ouvre la base, ou la crée. `contract` est la constante générée avec les
    /// interfaces : une bibliothèque d'une autre version est refusée avant d'y toucher.
    #[uniffi::constructor]
    pub async fn open(path: String, contract: String) -> Result<Self> {
        let library = contract_version();
        if contract != library {
            return Err(MemoraError::ContractMismatch {
                library,
                bindings: contract,
            });
        }
        Ok(Self(Worker::open(path).await?))
    }

    /// Ferme la base. L'opération en cours se termine, celles qui attendent et les
    /// suivantes échouent avec `Closed`. Peut être rappelée sans effet.
    pub async fn shutdown(&self) {
        self.0.close().await;
    }

    /// Du plus ancien au plus récent.
    pub async fn profiles(&self) -> Result<Vec<ProfileSummary>> {
        self.run(|store| Ok(all(store.list()?))).await
    }

    /// Profil ouvert en dernier, absent au premier lancement.
    pub async fn active_profile(&self) -> Result<Option<Profile>> {
        self.run(|store| {
            let Some(id) = store.active()? else {
                return Ok(None);
            };
            Ok(store.load(&id)?.map(Into::into))
        })
        .await
    }

    /// Le profil créé ne devient pas actif tout seul.
    pub async fn create_profile(&self, details: ProfileDetails) -> Result<Profile> {
        self.run(|store| Ok(profiles::create(store, details.try_into()?)?.into()))
            .await
    }

    /// Change de profil actif. Le choix est retrouvé au prochain lancement.
    pub async fn switch_profile(&self, profile: String) -> Result<Profile> {
        self.run(|store| Ok(profiles::switch(store, &ProfileId::new(profile))?.into()))
            .await
    }

    pub async fn subjects(&self, profile: String) -> Result<Vec<Subject>> {
        self.run(|store| Ok(all(subjects::list(store, &ProfileId::new(profile))?)))
            .await
    }

    /// Matières proposées pour le niveau et pas encore ajoutées. Rien n'est écrit.
    pub async fn suggested_subjects(&self, profile: String) -> Result<Vec<SubjectDetails>> {
        self.run(|store| Ok(all(subjects::suggestions(store, &ProfileId::new(profile))?)))
            .await
    }

    pub async fn create_subject(
        &self,
        profile: String,
        details: SubjectDetails,
    ) -> Result<Subject> {
        self.run(|store| {
            let details = details.try_into()?;
            Ok(subjects::create(store, &ProfileId::new(profile), details)?.into())
        })
        .await
    }

    /// Du plus ancien au plus récent.
    pub async fn chapters(&self, profile: String, subject: String) -> Result<Vec<Chapter>> {
        self.run(|store| {
            let subject = SubjectId::new(subject);
            let chapters = courses::chapters(store, &ProfileId::new(profile), &subject)?;
            Ok(all(chapters))
        })
        .await
    }

    /// Formulaire vierge daté du jour. Rien n'est enregistré.
    pub async fn draft_course(&self, profile: String, now_utc: i64) -> Result<NewCourse> {
        self.run(move |store| {
            Ok(new_course::draft(store, &ProfileId::new(profile), now_utc)?.into())
        })
        .await
    }

    /// Crée le cours et son J0 d'un bloc. Le même formulaire peut être renvoyé après un
    /// échec ou un doute.
    pub async fn create_course(&self, profile: String, form: NewCourse) -> Result<CreatedCourse> {
        self.run(|store| {
            let form = form.try_into()?;
            Ok(new_course::submit(store, &ProfileId::new(profile), form)?.into())
        })
        .await
    }

    /// Bulles d'Aujourd'hui, la plus prioritaire en tête.
    pub async fn due_groups(&self, profile: String, now_utc: i64) -> Result<Vec<DueGroup>> {
        self.run(move |store| {
            let due = group::due(store, &ProfileId::new(profile), now_utc)?;
            Ok(all(due.groups))
        })
        .await
    }

    /// Ouvre ou reprend les séances d'une bulle, avec leurs scores et leurs cases. Ouvrir
    /// ne valide rien.
    pub async fn open_group(
        &self,
        profile: String,
        chapter: String,
        now_utc: i64,
    ) -> Result<GroupSession> {
        self.run(move |store| {
            let chapter = ChapterId::new(chapter);
            Ok(group::open(store, &ProfileId::new(profile), &chapter, now_utc)?.into())
        })
        .await
    }

    /// Confirme l'auto-évaluation d'un J, de 0 à 100, et rend la bulle à jour. Un score
    /// hors bornes est refusé avec `RecallScore`, la séance attend toujours le sien.
    pub async fn confirm_score(
        &self,
        profile: String,
        chapter: String,
        review: String,
        score: i32,
        now_utc: i64,
    ) -> Result<GroupSession> {
        self.run(move |store| {
            let score = Score::new(score.into())?;
            let owner = ProfileId::new(profile);
            let chapter = ChapterId::new(chapter);
            let review = ReviewId::new(review);
            let group = group::confirm_score(store, &owner, &chapter, &review, score, now_utc)?;
            Ok(group.into())
        })
        .await
    }

    pub async fn check_notion(
        &self,
        profile: String,
        review: String,
        notion: String,
        checked: bool,
    ) -> Result<Review> {
        self.run(move |store| {
            let owner = ProfileId::new(profile);
            let (review, notion) = (ReviewId::new(review), NotionId::new(notion));
            Ok(review::check(store, &owner, &review, &notion, checked)?.into())
        })
        .await
    }

    pub async fn flag_notion(
        &self,
        profile: String,
        review: String,
        notion: String,
        difficult: bool,
    ) -> Result<Review> {
        self.run(move |store| {
            let owner = ProfileId::new(profile);
            let (review, notion) = (ReviewId::new(review), NotionId::new(notion));
            Ok(review::flag_difficult(store, &owner, &review, &notion, difficult)?.into())
        })
        .await
    }

    /// Termine la séance et fixe la suite. `version` et `key` sont celles de la séance
    /// affichée : répéter la même validation rend le même résultat, sans rien écrire.
    pub async fn finish_review(
        &self,
        profile: String,
        review: String,
        version: i64,
        key: String,
        now_utc: i64,
    ) -> Result<Outcome> {
        self.run(move |store| {
            let owner = ProfileId::new(profile);
            let (review, key) = (ReviewId::new(review), RequestKey::new(key));
            Ok(review::finish(store, &owner, &review, version, &key, now_utc)?.into())
        })
        .await
    }

    /// Jours de la vue qui contient `date` : séances faites et prochaines révisions.
    pub async fn planning(
        &self,
        profile: String,
        view: PlanningView,
        date: String,
        now_utc: i64,
    ) -> Result<Vec<PlanningDay>> {
        self.run(move |store| {
            let date = crate::dto::date(&date)?;
            let days = planning::view(store, &ProfileId::new(profile), view, date, now_utc)?;
            Ok(all(days))
        })
        .await
    }

    /// Ce que donnerait `score`, avec le calcul de la validation et sans rien écrire.
    /// Sans `date`, le premier jour où la révision peut être faite.
    pub async fn simulate(
        &self,
        profile: String,
        cycle: String,
        date: Option<String>,
        score: i32,
        now_utc: i64,
    ) -> Result<Simulation> {
        self.run(move |store| {
            let date = date.as_deref().map(crate::dto::date).transpose()?;
            let score = Score::new(score.into())?;
            let (owner, cycle) = (ProfileId::new(profile), CycleId::new(cycle));
            Ok(planning::simulate(store, &owner, &cycle, date, score, now_utc)?.into())
        })
        .await
    }
}

/// Absente de toute application (voir `Cargo.toml`).
#[cfg(feature = "provoked-panic")]
#[uniffi::export]
impl Memora {
    /// Panique au milieu d'une opération. `text` figure dans le message d'origine, et ne
    /// doit apparaître nulle part.
    pub async fn provoke_panic(&self, text: String) -> Result<()> {
        self.run(move |_| panic!("{text}")).await
    }
}
