//! Synchronisation d'un profil rattaché : accords, envoi et lecture des objets.
//!
//! Le service range des objets sans les comprendre. Il n'accepte une écriture que si
//! l'appareil connaissait la dernière révision : départager deux résultats revient à
//! l'élève, dans l'application, jamais au service.
use crate::{
    App,
    crypto::token_hash,
    error::Failure,
    http::{Body, Id},
    sessions::Session,
    turns::Work,
};
use axum::{
    Json,
    extract::{Query, State},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use std::collections::HashSet;
use uuid::Uuid;

/// Taille d'une requête d'envoi, d'un objet, et contenu d'une page de lecture.
pub const LARGEST_REQUEST: usize = 8 * 1024 * 1024;
const LARGEST_OBJECT: usize = 2 * 1024 * 1024;
const PAGE_BYTES: i64 = 4 * 1024 * 1024;
const PAGE: i64 = 200;
const MOST_OPERATIONS: usize = 200;
/// Contenu gardé pour un profil, avec un forfait par objet, même supprimé.
const LARGEST_PROFILE: i64 = 256 * 1024 * 1024;
const OBJECT_COST: i64 = 1000;
/// Dépassement permis aux marques de suppression.
const MARKS: i64 = 16 * 1024 * 1024;
/// Dernières clés gardées par profil. Plus ancienne, une opération répétée est en conflit.
const MOST_KEYS: i64 = 20_000;

/// Genres couverts par l'accord sur les J. Un genre inconnu est refusé.
const REVIEW_KINDS: &[&str] = &[
    "capacity", "chapter", "course", "cycle", "deck", "exam", "notion", "picture", "profile",
    "subject", "support",
];
/// Genres couverts par l'accord sur les copies : pièces et tout ce qui en dérive.
const DOCUMENT_KINDS: &[&str] = &["document"];

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Usage {
    Reviews,
    Documents,
}

impl Usage {
    fn purpose(self) -> &'static str {
        match self {
            Self::Reviews => "sync_reviews",
            Self::Documents => "sync_documents",
        }
    }
}

struct Settings {
    reviews: bool,
    documents: bool,
    epoch: Uuid,
    head: i64,
    purged: i64,
    bytes: i64,
}

fn shown(settings: Option<&Settings>) -> Value {
    json!({
        "reviews": settings.is_some_and(|s| s.reviews),
        "documents": settings.is_some_and(|s| s.documents),
        "epoch": settings.map(|s| s.epoch),
        "head": settings.map_or(0, |s| s.head),
    })
}

/// Réglages du profil, s'il est à ce compte. La ligne reste verrouillée : une écriture à
/// la fois par profil, donc des révisions visibles dans leur ordre.
async fn locked(
    db: &mut PgConnection,
    account: Uuid,
    profile: Uuid,
) -> Result<Option<Settings>, Failure> {
    let owned: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM profiles WHERE account_id = $1 AND id = $2)",
    )
    .bind(account)
    .bind(profile)
    .fetch_one(&mut *db)
    .await?;
    if !owned {
        return Err(Failure::NotFound);
    }
    let found: Option<(bool, bool, Uuid, i64, i64, i64)> = sqlx::query_as(
        "SELECT reviews, documents, epoch, head, purged, bytes FROM sync_profiles
         WHERE profile_id = $1 FOR UPDATE",
    )
    .bind(profile)
    .fetch_optional(db)
    .await?;
    Ok(found.map(
        |(reviews, documents, epoch, head, purged, bytes)| Settings {
            reviews,
            documents,
            epoch,
            head,
            purged,
            bytes,
        },
    ))
}

/// Les mêmes, si l'accord sur les J est actif et si l'appareil suit la même époque.
async fn active(
    db: &mut PgConnection,
    account: Uuid,
    profile: Uuid,
    epoch: Uuid,
) -> Result<Settings, Failure> {
    let settings = locked(db, account, profile).await?;
    let settings = settings.filter(|s| s.reviews);
    let settings = settings.ok_or(Failure::Closed("sync_inactive"))?;
    if settings.epoch != epoch {
        return Err(Failure::Outdated("epoch_changed"));
    }
    Ok(settings)
}

pub async fn show(
    State(app): State<App>,
    session: Session,
    Id(profile): Id,
) -> Result<Json<Value>, Failure> {
    let mut tx = Work::exchange(&app, &session, 0).await?;
    let settings = locked(&mut tx, session.account, profile).await?;
    Ok(Json(shown(settings.as_ref())))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agreement {
    usage: Usage,
    consent_version: String,
}

/// Verrou commun aux changements d'accord, dans l'ordre de la suppression du compte.
async fn lock_account(db: &mut PgConnection, account: Uuid) -> Result<(), Failure> {
    let known = sqlx::query("SELECT FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account)
        .execute(db)
        .await?;
    if known.rows_affected() == 0 {
        return Err(Failure::Refused("session_required"));
    }
    Ok(())
}

/// Accord donné pour un seul usage. Le répéter ne change rien, sauf pour un nouveau texte.
pub async fn agree(
    State(app): State<App>,
    session: Session,
    Id(profile): Id,
    Body(body): Body<Agreement>,
) -> Result<Json<Value>, Failure> {
    let mut tx = Work::exchange(&app, &session, 0).await?;
    lock_account(&mut tx, session.account).await?;
    let before = locked(&mut tx, session.account, profile).await?;
    if body.consent_version != app.rules.consent_version {
        return Err(Failure::Invalid("consent_version"));
    }
    let given = before.is_some_and(|s| match body.usage {
        Usage::Reviews => s.reviews,
        Usage::Documents => s.documents,
    });
    if !given {
        sqlx::query(
            "INSERT INTO sync_profiles (profile_id, reviews, documents, epoch)
             VALUES ($1, $2, NOT $2, $3) ON CONFLICT (profile_id) DO UPDATE SET
                 reviews = sync_profiles.reviews OR excluded.reviews,
                 documents = sync_profiles.documents OR excluded.documents,
                 -- Un appareil a pu lire au-delà des pièces cachées : il relit tout.
                 epoch = CASE WHEN excluded.documents AND (sync_profiles.purged > 0 OR EXISTS (
                         SELECT FROM sync_objects WHERE profile_id = $1 AND kind = ANY ($4)))
                     THEN excluded.epoch ELSE sync_profiles.epoch END",
        )
        .bind(profile)
        .bind(body.usage == Usage::Reviews)
        .bind(Uuid::new_v4())
        .bind(DOCUMENT_KINDS)
        .execute(&mut *tx)
        .await?;
    }
    let recorded: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM consents WHERE account_id = $1 AND profile_id = $2
             AND purpose = $3 AND version = $4 AND withdrawn_utc IS NULL)",
    )
    .bind(session.account)
    .bind(profile)
    .bind(body.usage.purpose())
    .bind(&body.consent_version)
    .fetch_one(&mut *tx)
    .await?;
    if !given || !recorded {
        let now = app.now();
        end_consent(&mut tx, session.account, profile, Some(body.usage), now).await?;
        sqlx::query(
            "INSERT INTO consents (account_id, purpose, version, given_utc, profile_id)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (account_id, purpose, profile_id, given_utc)
             DO UPDATE SET withdrawn_utc = NULL, version = excluded.version",
        )
        .bind(session.account)
        .bind(body.usage.purpose())
        .bind(body.consent_version)
        .bind(now)
        .bind(profile)
        .execute(&mut *tx)
        .await?;
    }
    let after = locked(&mut tx, session.account, profile).await?;
    tx.commit().await?;
    Ok(Json(shown(after.as_ref())))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Withdrawal {
    usage: Usage,
    /// Efface aussi ce que le service garde. Toujours vrai pour les copies.
    erase: bool,
}

/// Retrait d'un accord : plus aucun transfert dès la réponse, pour tous les appareils. Une
/// limite de débit ne le retarde pas.
pub async fn withdraw(
    State(app): State<App>,
    session: Session,
    Id(profile): Id,
    Body(body): Body<Withdrawal>,
) -> Result<Json<Value>, Failure> {
    let mut tx = Work::under(&app, &session, &app.turns.withdrawal).await?;
    lock_account(&mut tx, session.account).await?;
    if locked(&mut tx, session.account, profile).await?.is_some() {
        // Arrêter les J suspend les copies sans changer leur réglage.
        let column = match body.usage {
            Usage::Reviews => "UPDATE sync_profiles SET reviews = FALSE WHERE profile_id = $1",
            Usage::Documents => "UPDATE sync_profiles SET documents = FALSE WHERE profile_id = $1",
        };
        sqlx::query(column).bind(profile).execute(&mut *tx).await?;
        match body.usage {
            // Sans les cours, plus rien ne rattache les pièces : elles partent aussi.
            Usage::Reviews if body.erase => {
                erase(&mut tx, profile, &[REVIEW_KINDS, DOCUMENT_KINDS].concat()).await?;
            }
            Usage::Reviews => {}
            Usage::Documents => erase(&mut tx, profile, DOCUMENT_KINDS).await?,
        }
        let now = app.now();
        end_consent(&mut tx, session.account, profile, Some(body.usage), now).await?;
        // Rejouées après une restauration, sans quoi l'accord retiré y reviendrait.
        withdrawn(&mut tx, body.usage.purpose(), profile, now).await?;
        if body.usage == Usage::Reviews && body.erase {
            withdrawn(&mut tx, ERASED, profile, now).await?;
        }
    }
    let after = locked(&mut tx, session.account, profile).await?;
    tx.commit().await?;
    Ok(Json(shown(after.as_ref())))
}

/// Nature de la marque qui rejoue l'effacement demandé avec l'arrêt des J.
const ERASED: &str = "sync_erased";

async fn withdrawn(
    db: &mut PgConnection,
    kind: &str,
    profile: Uuid,
    at: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO deletions AS d (kind, object_id, deleted_utc) VALUES ($1, $2, $3)
         ON CONFLICT (kind, object_id)
         DO UPDATE SET deleted_utc = greatest(d.deleted_utc, excluded.deleted_utc)",
    )
    .bind(kind)
    .bind(profile)
    .bind(at)
    .execute(db)
    .await?;
    Ok(())
}

/// Rejoue un retrait sur une base restaurée. Un accord redonné depuis reste. `false` si
/// cette nature de marque n'est pas un retrait.
pub async fn withdraw_again(
    db: &mut PgConnection,
    kind: &str,
    profile: Uuid,
    at: i64,
) -> Result<bool, sqlx::Error> {
    let kinds = match kind {
        "sync_reviews" => Vec::new(),
        "sync_documents" => DOCUMENT_KINDS.to_vec(),
        ERASED => [REVIEW_KINDS, DOCUMENT_KINDS].concat(),
        _ => return Ok(false),
    };
    if kind != ERASED {
        sqlx::query(
            "UPDATE consents SET withdrawn_utc = $3
             WHERE profile_id = $1 AND purpose = $2 AND withdrawn_utc IS NULL
                 AND given_utc <= $3",
        )
        .bind(profile)
        .bind(kind)
        .bind(at)
        .execute(&mut *db)
        .await?;
        sqlx::query(
            "UPDATE sync_profiles SET
                 reviews = reviews AND ($2 <> 'sync_reviews' OR open.still),
                 documents = documents AND ($2 <> 'sync_documents' OR open.still)
             FROM (SELECT EXISTS (SELECT FROM consents WHERE profile_id = $1
                 AND purpose = $2 AND withdrawn_utc IS NULL) AS still) open
             WHERE profile_id = $1",
        )
        .bind(profile)
        .bind(kind)
        .execute(&mut *db)
        .await?;
    }
    sqlx::query(
        "DELETE FROM sync_objects WHERE profile_id = $1 AND kind = ANY ($2)
             AND content IS NOT NULL AND changed_utc <= $3",
    )
    .bind(profile)
    .bind(kinds)
    .bind(at)
    .execute(&mut *db)
    .await?;
    withdrawn(db, kind, profile, at).await?;
    Ok(true)
}

/// Oublie les marques d'un profil sur le point d'être effacé, ou de tous ceux du compte :
/// la marque du profil suffit. Le compte est déjà verrouillé.
pub async fn forget_marks(
    db: &mut PgConnection,
    account: Uuid,
    profile: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    // Même ordre que l'envoi : le profil, puis ses objets.
    let profiles: Vec<Uuid> = sqlx::query_scalar(
        "SELECT s.profile_id FROM sync_profiles s JOIN profiles p ON p.id = s.profile_id
         WHERE p.account_id = $1 AND ($2::uuid IS NULL OR p.id = $2)
         ORDER BY s.profile_id FOR UPDATE OF s",
    )
    .bind(account)
    .bind(profile)
    .fetch_all(&mut *db)
    .await?;
    sqlx::query(
        "DELETE FROM deletions WHERE (kind = 'object' AND object_id IN (
                 SELECT mark FROM sync_objects WHERE profile_id = ANY ($1)))
             OR (kind IN ('sync_reviews', 'sync_documents', 'sync_erased')
                 AND object_id = ANY ($1))",
    )
    .bind(profiles)
    .execute(db)
    .await?;
    Ok(())
}

/// Note la fin des accords d'un profil, tous usages confondus sans `usage`.
pub async fn end_consent(
    db: &mut PgConnection,
    account: Uuid,
    profile: Uuid,
    usage: Option<Usage>,
    now: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE consents SET withdrawn_utc = $4
         WHERE account_id = $1 AND profile_id = $2 AND withdrawn_utc IS NULL
             AND ($3::text IS NULL OR purpose = $3)",
    )
    .bind(account)
    .bind(profile)
    .bind(usage.map(Usage::purpose))
    .bind(now)
    .execute(db)
    .await?;
    Ok(())
}

/// Retire le contenu de ces genres sans laisser de marque : les appareils gardent les
/// leurs, une marque les leur ferait supprimer. Les suppressions déjà faites restent
/// marquées. L'époque change pour qu'un retour reparte d'une relecture.
async fn erase(db: &mut PgConnection, profile: Uuid, kinds: &[&str]) -> Result<(), sqlx::Error> {
    let gone = sqlx::query(
        "DELETE FROM sync_objects
         WHERE profile_id = $1 AND kind = ANY ($2) AND content IS NOT NULL",
    )
    .bind(profile)
    .bind(kinds)
    .execute(&mut *db)
    .await?;
    if gone.rows_affected() == 0 {
        return Ok(());
    }
    sqlx::query("DELETE FROM sync_operations WHERE profile_id = $1")
        .bind(profile)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "UPDATE sync_profiles SET epoch = $2, bytes = (
             SELECT coalesce(sum(coalesce(octet_length(content), 0)::bigint + $3), 0)::bigint
             FROM sync_objects WHERE profile_id = $1)
         WHERE profile_id = $1",
    )
    .bind(profile)
    .bind(Uuid::new_v4())
    .bind(OBJECT_COST)
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    epoch: Uuid,
    operations: Vec<Operation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    /// Tirée par l'appareil, gardée tant que la réponse n'est pas arrivée.
    key: Uuid,
    kind: String,
    id: String,
    /// Révision connue de l'appareil, 0 pour un objet neuf.
    base: i64,
    /// `null` supprime. Obligatoire : son oubli ne doit pas valoir une suppression.
    #[serde(deserialize_with = "present")]
    content: Option<String>,
}

fn present<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    let content = Option::<Value>::deserialize(from)?;
    Ok(content.map(|value| value.to_string()))
}

/// Lettres, chiffres, point et tiret : ni texte libre, ni nom de fichier.
fn valid_id(id: &str) -> bool {
    (1..=80).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
}

/// Applique les opérations dans l'ordre. Une opération en conflit n'écrit rien et
/// n'empêche pas les autres.
pub async fn push(
    State(app): State<App>,
    session: Session,
    Id(profile): Id,
    Body(body): Body<Batch>,
) -> Result<Json<Value>, Failure> {
    if body.operations.len() > MOST_OPERATIONS {
        return Err(Failure::Invalid("operations"));
    }
    let contents = body.operations.iter().filter_map(|o| o.content.as_ref());
    let bytes = contents.map(String::len).sum();
    let mut tx = Work::exchange(&app, &session, bytes).await?;
    // Deux profils du compte n'écrivent pas ensemble : le total resterait faux.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::uuid::text, 44))")
        .bind(session.account)
        .execute(&mut *tx)
        .await?;
    let mut settings = active(&mut tx, session.account, profile, body.epoch).await?;
    let others: i64 = sqlx::query_scalar(
        "SELECT coalesce(sum(s.bytes), 0)::bigint
         FROM sync_profiles s JOIN profiles p ON p.id = s.profile_id
         WHERE p.account_id = $1 AND p.id <> $2",
    )
    .bind(session.account)
    .bind(profile)
    .fetch_one(&mut *tx)
    .await?;
    let most = LARGEST_PROFILE.min(app.rules.account_bytes - others);
    let mut keys = HashSet::new();
    let mut results = Vec::with_capacity(body.operations.len());
    for operation in body.operations {
        if DOCUMENT_KINDS.contains(&&*operation.kind) {
            if !settings.documents {
                return Err(Failure::Closed("documents_inactive"));
            }
        } else if !REVIEW_KINDS.contains(&&*operation.kind) {
            return Err(Failure::Invalid("kind"));
        }
        if !valid_id(&operation.id) {
            return Err(Failure::Invalid("id"));
        }
        if operation.base < 0 || !keys.insert(operation.key) {
            return Err(Failure::Invalid("operations"));
        }
        let key = operation.key;
        let (status, revision) =
            apply(&mut tx, profile, &mut settings, most, operation, app.now()).await?;
        results.push(json!({ "key": key, "status": status, "revision": revision }));
    }
    sqlx::query("UPDATE sync_profiles SET head = $2, bytes = $3 WHERE profile_id = $1")
        .bind(profile)
        .bind(settings.head)
        .bind(settings.bytes)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM sync_operations WHERE profile_id = $1 AND revision <= $2")
        .bind(profile)
        .bind(settings.head - MOST_KEYS)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({ "results": results })))
}

async fn apply(
    db: &mut PgConnection,
    profile: Uuid,
    settings: &mut Settings,
    most: i64,
    operation: Operation,
    now: i64,
) -> Result<(&'static str, i64), Failure> {
    let Operation {
        key,
        kind,
        id,
        base,
        content,
    } = operation;
    let mark = object_mark(profile, &kind, &id);
    let done: Option<(i64, Uuid)> = sqlx::query_as(
        "SELECT revision, mark FROM sync_operations WHERE profile_id = $1 AND key = $2",
    )
    .bind(profile)
    .bind(key)
    .fetch_optional(&mut *db)
    .await?;
    if let Some((revision, written)) = done {
        if written != mark {
            return Err(Failure::Invalid("operations"));
        }
        return Ok(("accepted", revision));
    }
    let known: Option<(i64, Option<i64>)> = sqlx::query_as(
        "SELECT revision, octet_length(content)::bigint FROM sync_objects
         WHERE profile_id = $1 AND kind = $2 AND object_id = $3",
    )
    .bind(profile)
    .bind(&kind)
    .bind(&id)
    .fetch_optional(&mut *db)
    .await?;
    let (revision, size) = known.unwrap_or((0, None));
    if known.is_none() {
        // Supprimé, puis base restaurée d'avant sa création : il ne revient pas.
        let erased: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM deletions WHERE kind = 'object' AND object_id = $1)",
        )
        .bind(mark)
        .fetch_one(&mut *db)
        .await?;
        // Une image est désignée par son contenu : une autre fiche peut la montrer. Elle suit
        // le sort de sa fiche, qui ne revient pas.
        if erased && kind != "picture" {
            return Ok(("deleted", 0));
        }
    }
    if revision != base {
        return Ok(("conflict", revision));
    }
    // Une suppression est gardée même si l'objet est inconnu : après un effacement ou une
    // restauration, un autre appareil peut encore l'avoir et le renvoyer.
    let length = content.as_ref().map(String::len);
    if length.is_some_and(|length| length > LARGEST_OBJECT) {
        return Err(Failure::Invalid("too_large"));
    }
    let length = length.and_then(|length| i64::try_from(length).ok());
    let before = known.map_or(0, |_| size.unwrap_or(0) + OBJECT_COST);
    let growth = length.unwrap_or(0) + OBJECT_COST - before;
    settings.bytes += growth;
    // La marque d'une suppression peut dépasser un peu : son refus bloquerait celles qui font
    // de la place.
    let most = if content.is_none() {
        most + MARKS
    } else {
        most
    };
    if growth > 0 && settings.bytes > most {
        return Err(Failure::Invalid("too_much_data"));
    }
    settings.head += 1;
    sqlx::query(
        "INSERT INTO sync_objects
             (profile_id, kind, object_id, revision, content, mark, changed_utc)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (profile_id, kind, object_id) DO UPDATE SET
             revision = excluded.revision, content = excluded.content,
             changed_utc = excluded.changed_utc",
    )
    .bind(profile)
    .bind(&kind)
    .bind(&id)
    .bind(settings.head)
    .bind(&content)
    .bind(mark)
    .bind(now)
    .execute(&mut *db)
    .await?;
    // Un appareil qui connaît la suppression peut recréer l'objet, une image par exemple.
    let marked = if content.is_none() {
        "INSERT INTO deletions (kind, object_id, deleted_utc) VALUES ('object', $1, $2)
         ON CONFLICT (kind, object_id) DO UPDATE SET deleted_utc = excluded.deleted_utc"
    } else {
        "DELETE FROM deletions WHERE kind = 'object' AND object_id = $1 AND $2 > 0"
    };
    sqlx::query(marked)
        .bind(mark)
        .bind(now)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO sync_operations (profile_id, key, mark, revision, done_utc)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(profile)
    .bind(key)
    .bind(mark)
    .bind(settings.head)
    .bind(now)
    .execute(db)
    .await?;
    Ok(("accepted", settings.head))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cursor {
    epoch: Uuid,
    after: i64,
    /// Lecture entière commencée à 0 : aucune suppression oubliée ne lui manque.
    #[serde(default)]
    whole: bool,
}

/// Objets changés depuis `after`, du plus ancien changement au plus récent.
pub async fn pull(
    State(app): State<App>,
    session: Session,
    Id(profile): Id,
    cursor: Result<Query<Cursor>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Value>, Failure> {
    let Query(cursor) = cursor.map_err(|_| Failure::Invalid("cursor"))?;
    let mut tx = Work::exchange(&app, &session, 0).await?;
    let settings = active(&mut tx, session.account, profile, cursor.epoch).await?;
    if !(0..=settings.head).contains(&cursor.after) {
        return Err(Failure::Invalid("cursor"));
    }
    // Des suppressions ont pu être oubliées depuis : relire tout.
    if cursor.after > 0 && cursor.after < settings.purged && !cursor.whole {
        return Err(Failure::Outdated("cursor_expired"));
    }
    let mut kinds = REVIEW_KINDS.to_vec();
    if settings.documents {
        kinds.extend(DOCUMENT_KINDS);
    }
    // Au moins un objet par page, même plus gros qu'elle.
    let rows: Vec<(String, String, i64, Option<String>)> = sqlx::query_as(
        "SELECT kind, object_id, revision, content FROM (
             SELECT *, sum(coalesce(octet_length(content), 0)) OVER (ORDER BY revision)
                 - coalesce(octet_length(content), 0) AS before
             FROM (SELECT * FROM sync_objects
                   WHERE profile_id = $1 AND revision > $2 AND kind = ANY ($3)
                   ORDER BY revision LIMIT $4) page) sized
         WHERE before < $5 ORDER BY revision",
    )
    .bind(profile)
    .bind(cursor.after)
    .bind(kinds)
    .bind(PAGE)
    .bind(PAGE_BYTES)
    .fetch_all(&mut *tx)
    .await?;
    let last = rows.last().map(|row| row.2);
    let mut objects = Vec::with_capacity(rows.len());
    for (kind, id, revision, content) in rows {
        let content: Option<Value> = content
            .map(|text| serde_json::from_str(&text))
            .transpose()
            .map_err(|_| Failure::internal("objet synchronisé illisible"))?;
        objects.push(json!({
            "kind": kind, "id": id, "revision": revision, "content": content,
        }));
    }
    // Page vide : tout est lu jusqu'à `head`, y compris d'éventuelles pièces masquées.
    let next = last.unwrap_or(settings.head);
    Ok(Json(json!({
        "objects": objects, "next": next, "more": last.is_some() && next < settings.head,
    })))
}

/// Accords et taille de la copie de chaque profil, pour l'export du compte. Les objets se
/// lisent par `pull`, page par page.
pub async fn of(db: &sqlx::PgPool, account: Uuid) -> Result<Vec<Value>, Failure> {
    let rows: Vec<(Uuid, bool, bool, i64)> = sqlx::query_as(
        "SELECT s.profile_id, s.reviews, s.documents, (
             SELECT count(*) FROM sync_objects o
             WHERE o.profile_id = s.profile_id AND o.content IS NOT NULL)
         FROM sync_profiles s JOIN profiles p ON p.id = s.profile_id
         WHERE p.account_id = $1 ORDER BY p.created_utc, p.id",
    )
    .bind(account)
    .fetch_all(db)
    .await?;
    let shown = rows.into_iter().map(|(id, reviews, documents, objects)| {
        json!({
            "profile_id": id, "reviews": reviews, "documents": documents, "objects": objects,
        })
    });
    Ok(shown.collect())
}

/// Oublie les suppressions et les clés trop anciennes, profil par profil.
pub async fn purge(app: &App) -> Result<(), Failure> {
    let marks = app.now() - app.rules.deletion_marks;
    let keys = app.now() - app.rules.idle_session;
    sqlx::query(
        "DELETE FROM sync_operations WHERE ctid = ANY (ARRAY(
             SELECT ctid FROM sync_operations WHERE done_utc <= $1 FOR UPDATE SKIP LOCKED))",
    )
    .bind(keys)
    .execute(&app.db)
    .await?;
    let profiles: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT profile_id FROM sync_objects
         WHERE content IS NULL AND changed_utc <= $1",
    )
    .bind(marks)
    .fetch_all(&app.db)
    .await?;
    for profile in profiles {
        let mut tx = app.db.begin().await?;
        // Même ordre que l'envoi : le profil, puis ses objets.
        sqlx::query("SELECT FROM sync_profiles WHERE profile_id = $1 FOR UPDATE")
            .bind(profile)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "WITH gone AS (
                 DELETE FROM sync_objects
                 WHERE profile_id = $1 AND content IS NULL AND changed_utc <= $2
                 RETURNING revision)
             UPDATE sync_profiles
             SET purged = greatest(purged, (SELECT coalesce(max(revision), 0) FROM gone)),
                 bytes = greatest(bytes - $3 * (SELECT count(*) FROM gone), 0)
             WHERE profile_id = $1",
        )
        .bind(profile)
        .bind(marks)
        .bind(OBJECT_COST)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
    }
    Ok(())
}

/// Rejoue une suppression sur une base restaurée. Un objet recréé depuis reste.
pub async fn erase_again(db: &mut PgConnection, mark: Uuid, at: i64) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE sync_objects SET content = NULL, changed_utc = $2
         WHERE mark = $1 AND changed_utc <= $2",
    )
    .bind(mark)
    .bind(at)
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "INSERT INTO deletions AS d (kind, object_id, deleted_utc)
         SELECT 'object', $1, $2 WHERE NOT EXISTS (
             SELECT FROM sync_objects WHERE mark = $1 AND content IS NOT NULL)
         ON CONFLICT (kind, object_id)
         DO UPDATE SET deleted_utc = greatest(d.deleted_utc, excluded.deleted_utc)",
    )
    .bind(mark)
    .bind(at)
    .execute(db)
    .await?;
    Ok(())
}

/// Révisions sautées par seconde écoulée : bien plus que ce qu'un profil peut en écrire.
const REVISION_PACE: i64 = 1000;

/// À la fin d'une restauration : quota recompté, et nouvelle époque. Les révisions données
/// depuis la sauvegarde n'existent plus, chaque appareil relit tout et renvoie ce qui manque.
/// Aucune n'est donnée deux fois, même si la même sauvegarde est restaurée de nouveau : un
/// appareil reconnaît ainsi un contenu plus ancien.
pub async fn restarted(db: &mut PgConnection, now: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sync_operations")
        .execute(&mut *db)
        .await?;
    // L'accord d'un profil a pu être donné après la sauvegarde.
    sqlx::query(
        "INSERT INTO sync_profiles (profile_id, epoch)
         SELECT id, gen_random_uuid() FROM profiles ON CONFLICT DO NOTHING",
    )
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "UPDATE sync_profiles s SET epoch = gen_random_uuid(),
             head = greatest(head + 1, $2), bytes = (
             SELECT coalesce(sum(coalesce(octet_length(content), 0)::bigint + $1), 0)::bigint
             FROM sync_objects o WHERE o.profile_id = s.profile_id)",
    )
    .bind(OBJECT_COST)
    .bind(now * REVISION_PACE)
    .execute(db)
    .await?;
    Ok(())
}

fn object_mark(profile: Uuid, kind: &str, id: &str) -> Uuid {
    let hash = token_hash(&format!("{profile} {kind} {id}"));
    let mut mark = [0; 16];
    mark.copy_from_slice(&hash[..16]);
    Uuid::from_bytes(mark)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identifier_never_carries_a_file_name() {
        assert!(valid_id("0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f") && valid_id("a.1"));
        for refused in ["", "copie de maths", "photo/1", "é", &"a".repeat(81)] {
            assert!(!valid_id(refused), "{refused:?}");
        }
    }
}
