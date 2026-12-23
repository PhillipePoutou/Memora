//! Suites d'un cycle terminé sur plusieurs appareils (#44).
//!
//! Une suite est l'histoire complète d'un cycle : ses résultats dans l'ordre, ses
//! déplacements, ses séances et sa position. Deux appareils hors ligne prolongent la
//! même histoire. Des résultats identiques n'en font qu'une ; des résultats différents
//! en font deux, gardées entières jusqu'au choix de l'élève.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Adjusted {
    pub observed: i64,
    pub percent: i64,
    pub window_days: i64,
    pub days: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    pub id: String,
    pub cycle_version: i64,
    pub created_utc: i64,
    pub day: String,
    pub rule_version: i64,
    pub step: i64,
    pub threshold: i64,
    pub score: i64,
    pub due_day: Option<String>,
    pub adjustment: Option<Adjusted>,
}

impl Outcome {
    /// Même séance validée deux fois : même jour, même palier, même score.
    fn same(&self, other: &Self) -> bool {
        (&self.day, self.rule_version, self.step, self.score)
            == (&other.day, other.rule_version, other.step, other.score)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shift {
    pub cycle_version: i64,
    pub created_utc: i64,
    pub origin: String,
    pub from_day: String,
    pub to_day: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ticked {
    pub notion_id: String,
    pub position: i64,
    pub title: String,
    pub checked: i64,
}

/// Séance, sans sa clé de validation, qui ne quitte pas l'appareil.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sitting {
    pub id: String,
    pub cycle_version: i64,
    pub version: i64,
    pub created_utc: i64,
    pub score: Option<i64>,
    /// Présent une fois la séance terminée.
    pub reason: Option<String>,
    pub next_step: Option<i64>,
    pub next_lost: Option<i64>,
    pub next_due: Option<String>,
    pub items: Vec<Ticked>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub start_day: String,
    pub state: String,
    pub version: i64,
    pub rule_version: i64,
    pub step: i64,
    pub lost_step: Option<i64>,
    pub due_day: Option<String>,
    pub outcomes: Vec<Outcome>,
    pub shifts: Vec<Shift>,
    pub sittings: Vec<Sitting>,
}

impl Line {
    /// Désigne la suite : son dernier résultat.
    pub fn tail(&self) -> Option<&str> {
        self.outcomes.last().map(|o| o.id.as_str())
    }

    /// Reconnaît la même suite faite sur un autre appareil, où ses résultats ont d'autres
    /// identifiants.
    pub fn mark(&self) -> String {
        let results = self.outcomes.iter();
        let results =
            results.map(|o| format!("{} {} {} {}", o.day, o.rule_version, o.step, o.score));
        results.collect::<Vec<_>>().join(", ")
    }

    /// Nombre de premiers résultats identiques.
    pub fn shared(&self, other: &Self) -> usize {
        let pairs = self.outcomes.iter().zip(&other.outcomes);
        pairs.take_while(|(a, b)| a.same(b)).count()
    }

    /// Tous ses résultats sont au début de l'autre suite.
    pub fn within(&self, other: &Self) -> bool {
        self.shared(other) == self.outcomes.len()
    }

    /// L'élève a évalué une séance qu'il n'a pas encore terminée.
    fn evaluated(&self) -> bool {
        let current = |s: &&Sitting| s.cycle_version == self.version && s.reason.is_none();
        self.sittings
            .iter()
            .find(current)
            .is_some_and(|s| s.score.is_some())
    }
}

/// Un cycle entier, tel qu'il est synchronisé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shared {
    pub v: i64,
    pub chapter_id: Option<String>,
    pub course_id: Option<String>,
    pub notion_id: Option<String>,
    pub created_utc: i64,
    /// Suite en vigueur.
    pub line: Line,
    /// Autres suites, en attente d'un choix.
    pub others: Vec<Line>,
    /// Suites écartées par un choix, sous la forme de `Line::mark`.
    pub settled: BTreeSet<String>,
    /// Cycles finis ou arrêtés que l'élève a repris dans celui-ci.
    pub resumes: BTreeSet<String>,
    /// Cycles ouverts en même temps sur un autre appareil, réunis à celui-ci.
    pub joined: BTreeSet<String>,
}

impl Shared {
    pub fn target(&self) -> [Option<&str>; 3] {
        [
            self.chapter_id.as_deref(),
            self.course_id.as_deref(),
            self.notion_id.as_deref(),
        ]
    }

    fn lines(&self) -> impl Iterator<Item = &Line> {
        std::iter::once(&self.line).chain(&self.others)
    }

    /// Une plus grande version que toutes celles déjà montrées : une séance ouverte sur
    /// une autre suite devient périmée.
    pub fn next_version(&self) -> i64 {
        self.lines().map(|l| l.version).max().unwrap_or(0) + 1
    }
}

/// `longer` commence par les résultats de `mark`, ou n'a qu'eux.
fn begins(longer: &str, mark: &str) -> bool {
    let rest = longer.strip_prefix(mark);
    rest.is_some_and(|rest| rest.is_empty() || (!mark.is_empty() && rest.starts_with(", ")))
}

/// Réunit deux états du même cycle. `remote` l'emporte à égalité : chaque appareil
/// arrive ainsi au même état. Aucun résultat ne disparaît, sauf ceux qu'un choix de
/// l'élève a déjà écartés.
pub fn merge(base: Option<&Shared>, local: &Shared, remote: &Shared) -> Shared {
    if local == remote || base == Some(local) {
        return remote.clone();
    }
    if base == Some(remote) {
        return local.clone();
    }
    // Une marque retirée d'un côté l'a été parce que la question est posée de nouveau : elle
    // ne revient pas de l'autre.
    let kept_mark = |mark: &&String| {
        (local.settled.contains(*mark) && remote.settled.contains(*mark))
            || base.is_none_or(|base| !base.settled.contains(*mark))
    };
    let marks = local.settled.union(&remote.settled).filter(kept_mark);
    let mut settled: BTreeSet<String> = marks.cloned().collect();
    let (here, there) = (local.line.mark(), remote.line.mark());
    let related = |line: &str, mark: &str| begins(line, mark) || begins(mark, line);
    // Une marque connue des deux n'oppose personne.
    let rejected = |line: &str, by: &Shared, other: &Shared| {
        let mut own = by.settled.difference(&other.settled);
        own.any(|mark| related(line, mark))
    };
    // Deux choix opposés faits hors ligne, même suivis ou précédés d'autres séances : la
    // question est posée de nouveau.
    if rejected(&here, remote, local) && rejected(&there, local, remote) {
        settled.retain(|mark| !related(&here, mark) && !related(&there, mark));
    }
    let moved = base.is_some_and(|base| base.line.shifts != local.line.shifts);
    let keep_local = moved || local.line.evaluated();
    let mut kept: Vec<&Line> = Vec::new();
    let candidates = [&remote.line, &local.line]
        .into_iter()
        .chain(&remote.others)
        .chain(&local.others);
    for line in candidates {
        // Un appareil en retard peut n'avoir que le début d'une suite écartée.
        if settled.iter().any(|mark| begins(mark, &line.mark())) {
            continue;
        }
        match kept.iter().position(|k| line.within(k) || k.within(line)) {
            None => kept.push(line),
            Some(at) => {
                let longer = line.outcomes.len() > kept[at].outcomes.len();
                let equal = line.outcomes.len() == kept[at].outcomes.len();
                let local_wins = keep_local && std::ptr::eq(line, &local.line);
                if longer || (equal && local_wins) {
                    kept[at] = line;
                }
            }
        }
    }
    // Une suite allongée peut en rejoindre une autre.
    let mut distinct: Vec<Line> = Vec::new();
    for (at, line) in kept.iter().enumerate() {
        let repeated = kept.iter().enumerate().any(|(other, k)| {
            other != at && line.within(k) && (line.outcomes.len() < k.outcomes.len() || other < at)
        });
        if !repeated {
            distinct.push((*line).clone());
        }
    }
    let mut distinct = distinct.into_iter();
    let line = distinct.next().unwrap_or_else(|| remote.line.clone());
    let joined: BTreeSet<String> = local.joined.union(&remote.joined).cloned().collect();
    let resumes = local.resumes.union(&remote.resumes);
    let mut merged = Shared {
        line,
        others: distinct.collect(),
        settled,
        resumes: resumes
            .filter(|id| !joined.contains(*id))
            .cloned()
            .collect(),
        joined,
        ..remote.clone()
    };
    merged.others.sort_by(|a, b| a.tail().cmp(&b.tail()));
    // Une même version ne montre jamais deux états différents.
    let replaced =
        |shown: &Shared| merged.line != shown.line && merged.line.version <= shown.line.version;
    // Ni deux questions différentes : un choix ne porte que sur les suites montrées.
    let asked = |shown: &Shared| {
        !shown.others.is_empty()
            && !merged.others.is_empty()
            && merged.others != shown.others
            && merged.line.version <= shown.line.version
    };
    if replaced(local) || replaced(remote) || asked(local) || asked(remote) {
        let version = local.line.version.max(remote.line.version) + 1;
        follow(&mut merged.line, version);
    }
    merged
}

/// Change la version d'une suite, avec sa séance ouverte.
fn follow(line: &mut Line, version: i64) {
    let current = line.version;
    let open = |s: &&mut Sitting| s.cycle_version == current && s.reason.is_none();
    if let Some(sitting) = line.sittings.iter_mut().find(open) {
        sitting.cycle_version = version;
    }
    line.version = version;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(id: &str, version: i64, day: &str, step: i64, score: i64) -> Outcome {
        Outcome {
            id: id.into(),
            cycle_version: version,
            created_utc: 0,
            day: day.into(),
            rule_version: 2,
            step,
            threshold: 60,
            score,
            due_day: None,
            adjustment: None,
        }
    }

    /// Cycle dont les résultats sont `(identifiant, score)`, un par jour.
    fn cycle(outcomes: &[(&str, i64)]) -> Shared {
        let outcomes: Vec<_> = outcomes
            .iter()
            .enumerate()
            .map(|(at, (id, score))| {
                let at = at as i64;
                outcome(id, at + 1, &format!("2026-12-{}", 21 + at), at, *score)
            })
            .collect();
        Shared {
            v: 1,
            chapter_id: Some("c".into()),
            course_id: None,
            notion_id: None,
            created_utc: 0,
            line: Line {
                start_day: "2026-12-21".into(),
                state: "active".into(),
                version: outcomes.len() as i64 + 1,
                rule_version: 2,
                step: outcomes.len() as i64,
                lost_step: None,
                due_day: Some("2026-12-30".into()),
                outcomes,
                shifts: Vec::new(),
                sittings: Vec::new(),
            },
            others: Vec::new(),
            settled: BTreeSet::new(),
            resumes: BTreeSet::new(),
            joined: BTreeSet::new(),
        }
    }

    fn tails(cycle: &Shared) -> Vec<&str> {
        cycle.lines().filter_map(Line::tail).collect()
    }

    /// Choix de la suite en vigueur.
    fn settle(cycle: &Shared, keep: &str) -> Shared {
        let mut settled = cycle.settled.clone();
        settled.extend(
            cycle
                .lines()
                .filter(|l| l.tail() != Some(keep))
                .map(Line::mark),
        );
        let line = cycle.lines().find(|l| l.tail() == Some(keep)).unwrap();
        let mut line = line.clone();
        line.version = cycle.next_version();
        Shared {
            line,
            others: Vec::new(),
            settled,
            ..cycle.clone()
        }
    }

    #[test]
    fn opposite_choices_followed_by_a_review_ask_again() {
        let dispute = merge(
            Some(&cycle(&[("a", 80)])),
            &cycle(&[("a", 80), ("l", 40)]),
            &cycle(&[("a", 80), ("r", 90)]),
        );
        let mut here = settle(&dispute, "l");
        here.line
            .outcomes
            .push(outcome("m", 5, "2026-12-27", 3, 70));
        here.line.version += 1;
        let there = settle(&dispute, "r");
        for (l, r) in [(&here, &there), (&there, &here)] {
            let merged = merge(Some(&dispute), l, r);
            let mut found = tails(&merged);
            found.sort_unstable();
            assert_eq!(found, ["m", "r"]);
            assert!(merged.settled.is_empty());
        }
    }

    #[test]
    fn opposite_choices_preceded_by_a_review_ask_again() {
        let dispute = merge(
            Some(&cycle(&[("a", 80)])),
            &cycle(&[("a", 80), ("r", 90)]),
            &cycle(&[("a", 80), ("l", 40)]),
        );
        assert_eq!(tails(&dispute), ["l", "r"]);
        // Une séance de plus sur la suite en vigueur, puis le choix de l'autre.
        let mut longer = dispute.clone();
        let next = outcome("m", longer.line.version, "2026-12-27", 3, 70);
        longer.line.outcomes.push(next);
        longer.line.version += 1;
        let here = settle(&longer, "r");
        let there = settle(&dispute, "l");
        let mut later = here.clone();
        later
            .line
            .outcomes
            .push(outcome("n", 9, "2026-12-29", 3, 75));
        later.line.version += 1;
        for (here, tail) in [(&here, "r"), (&later, "n")] {
            for (l, r) in [(here, &there), (&there, here)] {
                let merged = merge(Some(&dispute), l, r);
                let mut found = tails(&merged);
                found.sort_unstable();
                assert_eq!(found, ["l", tail]);
                assert!(merged.settled.is_empty());
            }
        }
    }

    #[test]
    fn a_question_asked_again_survives_a_choice_already_shared() {
        let dispute = merge(
            Some(&cycle(&[("a", 80)])),
            &cycle(&[("a", 80), ("r", 90)]),
            &cycle(&[("a", 80), ("l", 40)]),
        );
        // A a déjà synchronisé son choix quand B, hors ligne, a fait l'autre.
        let shared = settle(&dispute, "l");
        let asked = merge(Some(&dispute), &settle(&dispute, "r"), &shared);
        assert_eq!(tails(&asked), ["l", "r"]);
        // Avant de le relire, A continue : une séance de plus, ou un simple changement.
        let mut more = shared.clone();
        let next = outcome("m", more.line.version, "2026-12-27", 3, 70);
        more.line.outcomes.push(next);
        more.line.version += 1;
        let mut touched = shared.clone();
        touched.line.created_for_test();
        for (local, tail) in [(&more, "m"), (&touched, "l")] {
            for (l, r) in [(local, &asked), (&asked, local)] {
                let merged = merge(Some(&shared), l, r);
                let mut found = tails(&merged);
                found.sort_unstable();
                assert_eq!(found, [tail, "r"]);
                assert!(merged.settled.is_empty());
            }
        }
    }

    #[test]
    fn a_mark_known_by_both_opposes_nobody() {
        // Une suite déjà écartée, prolongée depuis, est celle que chacun garde.
        let mut here = cycle(&[("l", 40), ("m", 70)]);
        here.settled.extend([cycle(&[("l", 40)]).line.mark()]);
        let mut there = here.clone();
        there.settled.insert(cycle(&[("r", 90)]).line.mark());
        here.line.created_for_test();
        let merged = merge(None, &here, &there);
        assert_eq!(tails(&merged), ["m"]);
        assert_eq!(merged.settled, there.settled);
    }

    #[test]
    fn a_third_result_makes_the_question_shown_outdated() {
        let base = cycle(&[("a", 80)]);
        let dispute = merge(
            Some(&base),
            &cycle(&[("a", 80), ("r", 90)]),
            &cycle(&[("a", 80), ("l", 40)]),
        );
        let late = cycle(&[("a", 80), ("t", 55)]);
        let merged = merge(Some(&base), &late, &dispute);
        assert_eq!(tails(&merged), ["l", "r", "t"]);
        assert!(merged.line.version > dispute.line.version);
        // Une fois cet état reçu, plus rien ne change.
        assert_eq!(merge(Some(&dispute), &dispute, &merged), merged);
    }

    #[test]
    fn the_start_of_a_rejected_line_does_not_ask_again() {
        let dispute = merge(
            Some(&cycle(&[("a", 80)])),
            &cycle(&[("a", 80), ("l", 40), ("m", 80)]),
            &cycle(&[("a", 80), ("r", 90)]),
        );
        let chosen = settle(&dispute, "r");
        let mut late = cycle(&[("a", 80), ("l", 40)]);
        late.line.version += 1;
        let merged = merge(Some(&cycle(&[("a", 80), ("l", 40)])), &late, &chosen);
        assert_eq!(tails(&merged), ["r"]);
        // Une séance de plus sur la suite écartée est un résultat jamais montré.
        let more = cycle(&[("a", 80), ("l", 40), ("m", 80), ("n", 60)]);
        assert_eq!(tails(&merge(None, &more, &chosen)), ["r", "n"]);
    }

    #[test]
    fn identical_results_are_one_and_the_same() {
        let base = cycle(&[]);
        let merged = merge(Some(&base), &cycle(&[("l", 40)]), &cycle(&[("r", 40)]));
        assert_eq!(tails(&merged), ["r"]);
        // Un autre jour n'est pas la même séance.
        let mut later = cycle(&[("l", 40)]);
        later.line.outcomes[0].day = "2026-12-22".into();
        let merged = merge(Some(&base), &later, &cycle(&[("r", 40)]));
        assert_eq!(tails(&merged), ["r", "l"]);
    }

    #[test]
    fn different_results_are_both_kept_and_every_device_agrees() {
        let base = cycle(&[("z", 80)]);
        let low = cycle(&[("z", 80), ("low", 40)]);
        let high = cycle(&[("z", 80), ("high", 90)]);
        let merged = merge(Some(&base), &high, &low);
        assert_eq!(tails(&merged), ["low", "high"]);
        assert!(merged.line.version > high.line.version);
        // L'autre appareil n'a rien changé depuis : il prend cet état.
        assert_eq!(merge(Some(&low), &low, &merged), merged);
        // Refaire la fusion ne change plus rien.
        let again = merge(Some(&low), &merged, &merged);
        assert_eq!(again, merged);
    }

    #[test]
    fn a_longer_history_contains_the_shorter_one() {
        let base = cycle(&[]);
        let short = cycle(&[("a", 40)]);
        let long = cycle(&[("b", 40), ("c", 70)]);
        for (local, remote) in [(&short, &long), (&long, &short)] {
            assert_eq!(tails(&merge(Some(&base), local, remote)), ["c"]);
        }
    }

    #[test]
    fn a_late_device_does_not_bring_a_rejected_result_back() {
        let disputed = merge(
            Some(&cycle(&[])),
            &cycle(&[("high", 90)]),
            &cycle(&[("low", 40)]),
        );
        let chosen = settle(&disputed, "high");
        // Il a seulement coché une case de la suite écartée.
        let mut late = disputed.clone();
        late.line.created_for_test();
        let merged = merge(Some(&disputed), &late, &chosen);
        assert_eq!(tails(&merged), ["high"]);
        // Il a fait une séance de plus : rien n'est jeté sans demander.
        let mut more = disputed.clone();
        more.line
            .outcomes
            .push(outcome("new", 9, "2026-12-29", 1, 55));
        let merged = merge(Some(&disputed), &more, &chosen);
        assert_eq!(tails(&merged), ["high", "new"]);
        // L'appareil d'avant le conflit ne le rouvre pas non plus.
        let old = cycle(&[("autre", 40)]);
        assert_eq!(tails(&merge(None, &old, &chosen)), ["high"]);
    }

    #[test]
    fn opposite_choices_ask_again() {
        let disputed = merge(
            Some(&cycle(&[])),
            &cycle(&[("high", 90)]),
            &cycle(&[("low", 40)]),
        );
        let (high, low) = (settle(&disputed, "high"), settle(&disputed, "low"));
        let merged = merge(Some(&disputed), &high, &low);
        assert_eq!(tails(&merged), ["low", "high"]);
        assert!(merged.settled.is_empty());
        // La même décision des deux côtés n'en demande pas une autre.
        let merged = merge(Some(&disputed), &high, &settle(&disputed, "high"));
        assert_eq!(tails(&merged), ["high"]);
    }

    #[test]
    fn a_move_or_an_evaluated_session_survives_when_nothing_was_validated() {
        let base = cycle(&[("a", 80)]);
        let shift = |day: &str| Shift {
            cycle_version: 2,
            created_utc: 0,
            origin: "manual".into(),
            from_day: "2026-12-30".into(),
            to_day: day.into(),
        };
        let mut local = base.clone();
        local.line.shifts.push(shift("2026-12-31"));
        local.line.due_day = Some("2026-12-31".into());
        local.line.version = 3;
        let mut remote = base.clone();
        remote.line.shifts.push(shift("2027-01-02"));
        remote.line.version = 3;
        let merged = merge(Some(&base), &local, &remote);
        assert_eq!(merged.line.due_day, local.line.due_day);
        assert_eq!(merged.line.version, 4);
        // Une séance validée ailleurs rend le déplacement sans objet.
        let done = cycle(&[("a", 80), ("b", 70)]);
        let merged = merge(Some(&base), &local, &done);
        assert_eq!(tails(&merged), ["b"]);
        assert!(merged.line.shifts.is_empty() && merged.line.version == 4);
    }

    impl Line {
        /// Un changement sans résultat nouveau.
        fn created_for_test(&mut self) {
            self.sittings.push(Sitting {
                id: "s".into(),
                cycle_version: self.version,
                version: 1,
                created_utc: 0,
                score: None,
                reason: None,
                next_step: None,
                next_lost: None,
                next_due: None,
                items: Vec::new(),
            });
        }
    }
}
