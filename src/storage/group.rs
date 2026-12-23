use super::{Result, Store, StoreError};
use crate::{
    domain::{profile::ProfileId, review::ReviewId},
    usecases::group::Groups,
};
use chrono::NaiveDate;
use rusqlite::{OptionalExtension, params};

impl Groups for Store {
    type Error = StoreError;

    fn load_scores_complete(
        &self,
        owner: &ProfileId,
        review: &ReviewId,
        today: NaiveDate,
    ) -> Result<Option<bool>> {
        // Une seule requête : la réponse est cohérente.
        Ok(self
            .0
            .query_row(
                "WITH located AS (
                     SELECT k.id, k.state, k.due_day, k.version,
                         coalesce(k.chapter_id, c.chapter_id) AS chapter
                     FROM cycles k
                     LEFT JOIN notions n
                         ON n.profile_id = k.profile_id AND n.id = k.notion_id
                     LEFT JOIN courses c
                         ON c.profile_id = k.profile_id
                         AND c.id = coalesce(k.course_id, n.course_id)
                     WHERE k.profile_id = ?1
                 )
                 SELECT v.score IS NOT NULL AND NOT EXISTS(
                     SELECT 1 FROM located m
                     WHERE m.chapter = o.chapter AND m.state = 'active' AND m.due_day <= ?3
                         -- Une séance terminée n'attend pas le retour de son propre J.
                         AND NOT (v.request_key IS NOT NULL AND m.id = o.id)
                         AND NOT EXISTS(
                             SELECT 1 FROM reviews r
                             WHERE r.profile_id = ?1 AND r.cycle_id = m.id
                                 AND r.cycle_version = m.version AND r.score IS NOT NULL
                         )
                 )
                 FROM reviews v JOIN located o ON o.id = v.cycle_id
                 WHERE v.profile_id = ?1 AND v.id = ?2",
                params![owner.as_str(), review.as_str(), today.to_string()],
                |r| r.get(0),
            )
            .optional()?)
    }
}
