//! Icônes de matières (MJ-DESIGN-002). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        color::{Color, TEXT_CONTRAST, background},
        course::{ChapterDetails, CourseDetails},
        cycle::Target,
        planning::View,
        preferences::{Preferences, Theme},
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        subject::{IconId, PALETTE, Subject, SubjectDetails},
        subject_icon::{CATALOG, subject_mark},
    },
    storage::Store,
    usecases::{Error, courses, planning, profiles, review, subjects},
};
use std::collections::BTreeSet;

const THEMES: [Theme; 2] = [Theme::Light, Theme::Dark];

fn owner(store: &Store) -> ProfileId {
    let details = ProfileDetails {
        name: "Élève".into(),
        program: Some(Program::College(CollegeGrade::Sixieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    profiles::create(store, details).unwrap().id
}

fn maths(store: &Store, owner: &ProfileId, icon: &str) -> Subject {
    let details = SubjectDetails {
        icon: icon.parse().unwrap(),
        ..SubjectDetails::new("Maths", PALETTE[0])
    };
    subjects::create(store, owner, details).unwrap()
}

fn id(text: &str) -> IconId {
    text.parse().unwrap()
}

#[test]
fn every_catalog_entry_has_its_drawing_and_every_drawing_its_entry() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/matieres");
    let drawings: BTreeSet<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "svg"))
        .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect();
    let ids: BTreeSet<String> = CATALOG.iter().map(|icon| icon.id.to_owned()).collect();
    assert_eq!(ids.len(), CATALOG.len(), "identifiant en double");
    assert_eq!(ids, drawings);
}

/// Ces valeurs sont enregistrées chez les élèves : en renommer ou en retirer une
/// ferait passer leurs matières au pictogramme générique. La liste ne fait que
/// s'allonger.
#[test]
fn delivered_identifiers_never_change() {
    let delivered = [
        "generic",
        "french",
        "mathematics",
        "history-geography",
        "civics",
        "languages",
        "ancient-languages",
        "philosophy",
        "economics",
        "science",
        "physics-chemistry",
        "life-earth-science",
        "technology",
        "computing",
        "health",
        "arts",
        "music",
        "sport",
    ];
    for id in delivered {
        assert!(CATALOG.iter().any(|icon| icon.id == id), "{id}");
    }
}

#[test]
fn every_entry_is_named_in_french_and_can_be_stored() {
    assert_eq!(CATALOG[0].id, IconId::default().as_str());
    let labels: BTreeSet<&str> = CATALOG.iter().map(|icon| icon.label).collect();
    assert_eq!(labels.len(), CATALOG.len());
    for icon in &CATALOG {
        assert_eq!(id(icon.id).as_str(), icon.id);
        assert!(!icon.label.is_empty());
        assert!(icon.alt.starts_with("Pictogramme "), "{}", icon.id);
    }
}

/// Un dessin ne porte aucune couleur propre : la teinte vient de l'écran.
#[test]
fn every_drawing_can_be_tinted() {
    for icon in &CATALOG {
        let svg = icon.svg;
        assert!(svg.starts_with("<svg "), "{}", icon.id);
        // Sans lui, un tracé serait rempli en noir.
        let root = svg.split('>').next().unwrap();
        assert!(root.contains(r#"fill="none""#), "{}", icon.id);
        assert!(svg.contains(r#"viewBox="0 0 24 24""#), "{}", icon.id);
        assert!(svg.contains(r#"stroke="currentColor""#), "{}", icon.id);
        for attribute in ["fill=\"", "stroke=\""] {
            for value in svg.split(attribute).skip(1) {
                let value = value.split('"').next().unwrap();
                assert!(["none", "currentColor"].contains(&value), "{}", icon.id);
            }
        }
        for forbidden in ["#", "'", "style", "<text", "<image", "href", "<script"] {
            assert!(!svg.contains(forbidden), "{} : {forbidden}", icon.id);
        }
    }
}

#[test]
fn an_unknown_icon_is_shown_as_generic_without_losing_the_subject() {
    let db = TempDb::new("icon-unknown");
    let store = Store::open(db.path()).unwrap();
    let owner = owner(&store);
    let saved = maths(&store, &owner, "from-a-later-version");
    let details = &saved.details;
    let shown = subject_mark(&details.icon, details.color, Theme::Dark);
    assert_eq!(shown.icon.id, "generic");
    assert_eq!(shown.icon.alt, "Pictogramme de matière");
    assert_eq!(
        subjects::list(&store, &owner).unwrap(),
        std::slice::from_ref(&saved)
    );
    let recolored = subjects::recolor(&store, &owner, &saved.id, saved.version, "#000000");
    let recolored = recolored.unwrap();
    assert_eq!(recolored.details.icon.as_str(), "from-a-later-version");
    assert_eq!(recolored.details.name, "Maths");
}

#[test]
fn changing_the_icon_keeps_the_color_and_changing_the_color_keeps_the_icon() {
    let db = TempDb::new("icon-change");
    let store = Store::open(db.path()).unwrap();
    let owner = owner(&store);
    let first = maths(&store, &owner, "mathematics");
    let second =
        subjects::change_icon(&store, &owner, &first.id, first.version, "computing").unwrap();
    let expected = SubjectDetails {
        icon: id("computing"),
        ..first.details.clone()
    };
    assert_eq!(second.details, expected);
    let third = subjects::recolor(&store, &owner, &first.id, second.version, "#FFFF00").unwrap();
    let expected = SubjectDetails {
        color: "#FFFF00".parse().unwrap(),
        ..second.details
    };
    assert_eq!(third.details, expected);

    let change = |version, icon| subjects::change_icon(&store, &owner, &first.id, version, icon);
    assert_eq!(
        change(third.version, "Pas valide"),
        Err(Error::Invalid(Invalid::Icon))
    );
    assert_eq!(change(first.version, "music"), Err(Error::Conflict));
    assert_eq!(subjects::get(&store, &owner, &first.id), Ok(third));
}

/// Le planning et la fiche d'un J rendent de quoi retrouver le même pictogramme
/// que la matière. Les écrans eux-mêmes restent à vérifier.
#[test]
fn planning_session_and_subject_give_the_same_mark() {
    // Midi UTC, le 21 décembre 2026.
    let now = 1_797_854_400;
    let day = "2026-12-21".parse().unwrap();
    let db = TempDb::new("icon-screens");
    let store = Store::open(db.path()).unwrap();
    let owner = owner(&store);
    let subject = maths(&store, &owner, "generic");
    let chapter = ChapterDetails::new("Fractions");
    let chapter = courses::create_chapter(&store, &owner, &subject.id, chapter).unwrap();
    let course = CourseDetails::new(day);
    let course = courses::create_course(&store, &owner, &chapter.id, course).unwrap();
    let cycle = courses::open_cycle(&store, &owner, &Target::Course(course.id), day).unwrap();
    let changed = subjects::change_icon(&store, &owner, &subject.id, subject.version, "music");
    let details = changed.unwrap().details;

    let days = planning::view(&store, &owner, View::Day, day, now).unwrap();
    let card = &days[0].entries[0].card;
    let sheet = review::open(&store, &owner, &cycle.id, now).unwrap().sheet;
    for theme in THEMES {
        let expected = subject_mark(&details.icon, details.color, theme);
        assert_eq!(expected.icon.id, "music");
        let planned = subject_mark(&card.subject_icon, card.subject_color, theme);
        assert_eq!(planned, expected);
        let opened = subject_mark(&sheet.subject_icon, sheet.subject_color, theme);
        assert_eq!(opened, expected);
    }
}

/// La teinte reste une nuance du choix : les couleurs proposées ne virent ni au
/// noir ni au blanc.
#[test]
fn a_starting_color_keeps_its_hue() {
    for color in PALETTE {
        for theme in THEMES {
            let tint = subject_mark(&IconId::default(), color, theme).tint;
            let hue = (tint.to_hsv().hue - color.to_hsv().hue).abs();
            assert!(
                tint.to_hsv().saturation > 0.0 && hue < 2.0,
                "{color} {theme:?}"
            );
        }
    }
}

#[test]
fn the_tint_stays_readable_even_for_extreme_colors() {
    let extremes = [
        "#000000", "#FFFFFF", "#FF0000", "#00FF00", "#0000FF", "#FFFF00", "#00FFFF", "#FF00FF",
        "#808080", "#F7F5FF", "#120F1F",
    ];
    let colors = extremes.map(|hex| hex.parse::<Color>().unwrap());
    for color in colors.into_iter().chain(PALETTE) {
        for theme in THEMES {
            let tint = subject_mark(&IconId::default(), color, theme).tint;
            let ground = background(theme);
            assert!(tint.contrast(ground) >= TEXT_CONTRAST, "{color} {theme:?}");
            if color.contrast(ground) >= TEXT_CONTRAST {
                assert_eq!(tint, color);
            }
        }
    }
}
