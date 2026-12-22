mod common;

use common::TempDb;
use memora::{
    domain::{
        capacity::{
            Capacity, InvalidCapacity, LONGEST_LEAVE, Limit, NaiveDate, Task, TaskKind, Weekday,
            impact,
        },
        preferences::Preferences,
        profile::{ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
    },
    storage::Store,
    usecases::{
        Error,
        capacity::{preview, save, settings},
        profiles::create,
    },
};

const WEEK: [Weekday; 7] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
    Weekday::Sat,
    Weekday::Sun,
];

/// Jour de janvier 2027. Le 4 est un lundi.
fn jan(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2027, 1, day).unwrap()
}

fn review(id: &str, due: NaiveDate) -> Task {
    Task {
        id: id.into(),
        due,
        kind: TaskKind::Review,
    }
}

fn uniform(revisions: u32) -> Capacity {
    let mut capacity = Capacity::default();
    for day in WEEK {
        capacity.set_weekly(day, Some(Limit::new(revisions)));
    }
    capacity
}

fn student(store: &Store, name: &str) -> ProfileId {
    let details = ProfileDetails {
        name: name.into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    create(store, details).unwrap().id
}

#[test]
fn each_change_reaches_only_its_weekday_and_survives_restart() {
    let db = TempDb::new("weekly");
    let store = Store::open(db.path()).unwrap();
    let id = student(&store, "Élève");
    let other = student(&store, "Autre");
    let mut saved = settings(&store, &id).unwrap();
    assert_eq!((saved.version, &saved.capacity), (0, &Capacity::default()));

    for (number, changed) in (1..).zip(WEEK) {
        let mut capacity = saved.capacity.clone();
        capacity.set_weekly(changed, Some(Limit::new(number)));
        saved = save(&store, &id, saved.version, &capacity).unwrap();
        // Deux semaines : chaque date suit le plafond de son jour.
        for (offset, date) in jan(4).iter_days().take(14).enumerate() {
            let day = offset as u32 % 7 + 1;
            let expected = (day <= number).then(|| Limit::new(day));
            assert_eq!(saved.capacity.on(date), expected, "{date}");
        }
    }
    drop(store);

    let store = Store::open(db.path()).unwrap();
    assert_eq!(settings(&store, &id).unwrap(), saved);
    assert_eq!(
        settings(&store, &other).unwrap().capacity,
        Capacity::default()
    );

    // Retirer un plafond ne rend pas le jour indisponible.
    let mut capacity = saved.capacity.clone();
    capacity.set_weekly(Weekday::Wed, None);
    let saved = save(&store, &id, saved.version, &capacity).unwrap();
    assert_eq!(settings(&store, &id).unwrap(), saved);
    assert_eq!(saved.capacity.on(jan(6)), None);
    assert_eq!(saved.capacity.on(jan(7)), Some(Limit::new(4)));
}

#[test]
fn saving_one_profile_leaves_the_others_untouched() {
    let db = TempDb::new("capacity-isolation");
    let store = Store::open(db.path()).unwrap();
    let a = student(&store, "A");
    let b = student(&store, "B");
    let mut capacity = uniform(6);
    capacity.add_leave(jan(5), jan(6)).unwrap();
    let kept = save(&store, &a, 0, &capacity).unwrap();
    let saved = save(&store, &b, 0, &capacity).unwrap();
    // Même date de congé chez les deux, puis B retire tout.
    let emptied = save(&store, &b, saved.version, &Capacity::default()).unwrap();
    drop(store);

    let store = Store::open(db.path()).unwrap();
    assert_eq!(settings(&store, &a).unwrap(), kept);
    assert_eq!(settings(&store, &b).unwrap(), emptied);
}

#[test]
fn leave_overrides_the_week_until_removed() {
    let db = TempDb::new("leave");
    let store = Store::open(db.path()).unwrap();
    let id = student(&store, "Élève");
    let mut capacity = uniform(6);
    capacity.add_leave(jan(5), jan(8)).unwrap();
    capacity.add_leave(jan(8), jan(9)).unwrap();
    let saved = save(&store, &id, 0, &capacity).unwrap();
    drop(store);

    let store = Store::open(db.path()).unwrap();
    let mut read = settings(&store, &id).unwrap();
    assert_eq!(read, saved);
    let off = Some(Limit::UNAVAILABLE);
    let six = Some(Limit::new(6));
    assert_eq!(
        [4, 5, 9, 10, 12].map(|day| read.capacity.on(jan(day))),
        [six, off, off, six, six]
    );
    read.capacity.remove_leave(jan(6), jan(20)).unwrap();
    let read = save(&store, &id, read.version, &read.capacity).unwrap();
    assert_eq!(read.capacity.leave().collect::<Vec<_>>(), [jan(5)]);
    assert_eq!(settings(&store, &id).unwrap(), read);
}

#[test]
fn every_due_task_is_flagged_at_zero_capacity() {
    let mut capacity = uniform(6);
    capacity.set_weekly(Weekday::Wed, Some(Limit::UNAVAILABLE));
    capacity.add_leave(jan(8), jan(8)).unwrap();
    let preparation = Task {
        kind: TaskKind::Preparation,
        ..review("preparation", jan(8))
    };
    let tasks = [
        review("en retard", jan(1)),
        review("du jour", jan(6)),
        review("libre", jan(7)),
        preparation.clone(),
        review("mercredi suivant", jan(13)),
    ];
    // Mercredi 6 : le retard est dû le jour même.
    let loads = capacity.loads(&tasks, jan(6));
    let flagged: Vec<_> = loads
        .iter()
        .filter(|day| day.is_unavailable())
        .flat_map(|day| day.tasks.iter().map(|task| (day.date, task.id.as_str())))
        .collect();
    assert_eq!(
        flagged,
        [
            (jan(6), "en retard"),
            (jan(6), "du jour"),
            (jan(8), "preparation"),
            (jan(13), "mercredi suivant"),
        ]
    );
    let kept: Vec<_> = loads.iter().flat_map(|day| day.tasks.clone()).collect();
    assert_eq!(kept, tasks, "dates d'origine comprises");

    // Sans aucune disponibilité, tout est signalé.
    let loads = uniform(0).loads(&tasks, jan(6));
    assert!(loads.iter().all(|day| day.is_unavailable()));
    assert_eq!(
        loads.iter().map(|day| day.excess()).sum::<usize>(),
        tasks.len()
    );
}

#[test]
fn load_counts_each_cycle_and_preparation() {
    let preparation = Task {
        kind: TaskKind::Preparation,
        ..review("preparation", jan(4))
    };
    // Deux cycles d'un même chapitre comptent pour deux places.
    let tasks = [
        review("cours 1", jan(4)),
        review("cours 2", jan(4)),
        preparation,
    ];
    for (limit, excess) in [(2, 1), (3, 0), (u32::MAX, 0)] {
        let [day] = &uniform(limit).loads(&tasks, jan(4))[..] else {
            panic!("un seul jour");
        };
        assert_eq!((day.tasks.len(), day.excess()), (3, excess));
        assert!(!day.is_unavailable());
    }
    assert_eq!(Capacity::default().loads(&tasks, jan(4))[0].excess(), 0);
    assert_eq!(uniform(0).loads(&[], jan(4)), []);
}

#[test]
fn an_adjustment_shows_its_impact_before_anything_changes() {
    let db = TempDb::new("impact");
    let store = Store::open(db.path()).unwrap();
    let id = student(&store, "Élève");
    let current = save(&store, &id, 0, &uniform(6)).unwrap();
    let tasks: Vec<Task> = [(4, 6), (5, 3), (6, 4)]
        .into_iter()
        .flat_map(|(day, count)| (0..count).map(move |n| review(&format!("{day}-{n}"), jan(day))))
        .collect();
    let before = tasks.clone();

    let mut proposed = current.capacity.clone();
    proposed.set_weekly(Weekday::Mon, Some(Limit::new(2)));
    proposed.set_weekly(Weekday::Thu, Some(Limit::new(1))); // aucune tâche ce jour-là
    proposed.add_leave(jan(6), jan(6)).unwrap();
    let impacts = preview(&store, &id, current.version, &proposed, &tasks, jan(4)).unwrap();
    let shown: Vec<_> = impacts
        .iter()
        .map(|i| {
            (
                i.day.date,
                i.previous.map(Limit::revisions),
                i.day.capacity.map(Limit::revisions),
                i.day.tasks.len(),
                i.day.excess(),
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            (jan(4), Some(6), Some(2), 6, 4),
            (jan(6), Some(6), Some(0), 4, 4),
        ]
    );
    assert_eq!(tasks, before, "les tâches sont conservées");
    assert_eq!(settings(&store, &id).unwrap(), current, "rien n'est écrit");
    assert_eq!(impact(&proposed, &proposed, &tasks, jan(4)), []);

    let saved = save(&store, &id, current.version, &proposed).unwrap();
    assert_eq!(saved.capacity, proposed);
    let loads = saved.capacity.loads(&tasks, jan(4));
    assert_eq!(
        loads.iter().map(|day| day.tasks.len()).sum::<usize>(),
        tasks.len()
    );
}

#[test]
fn negative_or_fractional_values_are_refused() {
    for text in [
        "-1",
        "-0",
        "+5",
        "+0",
        "1.5",
        "1,5",
        "3.0",
        "",
        " ",
        "six",
        "4294967296",
    ] {
        assert_eq!(
            text.parse::<Limit>(),
            Err(InvalidCapacity::Limit),
            "{text:?}"
        );
    }
    for number in [
        -1.0,
        -0.5,
        0.5,
        2.000001,
        f64::NAN,
        f64::INFINITY,
        4294967296.0,
    ] {
        assert_eq!(
            Limit::try_from(number),
            Err(InvalidCapacity::Limit),
            "{number}"
        );
    }
    assert_eq!(" 0 ".parse(), Ok(Limit::UNAVAILABLE));
    assert_eq!("12".parse(), Ok(Limit::new(12)));
    assert_eq!(Limit::try_from(-0.0), Ok(Limit::UNAVAILABLE));
    assert_eq!(Limit::try_from(4294967295.0), Ok(Limit::new(u32::MAX)));
}

#[test]
fn wrong_periods_change_nothing() {
    let longest = jan(1).iter_days().nth(LONGEST_LEAVE as usize - 1).unwrap();
    let too_long = longest.succ_opt().unwrap();
    let far = NaiveDate::from_ymd_opt(10_000, 1, 1).unwrap();
    let mut capacity = Capacity::default();
    for (first, last) in [(jan(2), jan(1)), (jan(1), too_long), (far, far)] {
        assert_eq!(
            capacity.add_leave(first, last),
            Err(InvalidCapacity::Period)
        );
        assert_eq!(
            capacity.remove_leave(first, last),
            Err(InvalidCapacity::Period)
        );
    }
    assert_eq!(capacity, Capacity::default());
    capacity.add_leave(jan(1), longest).unwrap();
    assert_eq!(capacity.leave().count(), LONGEST_LEAVE as usize);
}

#[test]
fn stale_or_unknown_settings_are_refused() {
    let db = TempDb::new("capacity-conflict");
    let store = Store::open(db.path()).unwrap();
    let elsewhere = Store::open(db.path()).unwrap();
    let id = student(&store, "Élève");
    let saved = save(&elsewhere, &id, 0, &uniform(6)).unwrap();
    assert_eq!(saved.version, 1);
    assert_eq!(save(&store, &id, 0, &uniform(2)), Err(Error::Conflict));
    assert_eq!(
        preview(&store, &id, 0, &uniform(2), &[], jan(4)),
        Err(Error::Conflict)
    );
    // Renvoyer les mêmes réglages ne crée pas de version.
    assert_eq!(save(&store, &id, 1, &saved.capacity), Ok(saved.clone()));
    assert_eq!(settings(&store, &id), Ok(saved));

    let unknown = ProfileId::new("inconnu");
    assert_eq!(settings(&store, &unknown), Err(Error::NotFound));
    assert_eq!(save(&store, &unknown, 0, &uniform(1)), Err(Error::NotFound));
    assert_eq!(
        preview(&store, &unknown, 0, &uniform(1), &[], jan(4)),
        Err(Error::NotFound)
    );
}
