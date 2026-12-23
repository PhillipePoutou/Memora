//! Fiches mémo en blocs (MJ-SUPPORT-003). Données fictives seulement.
mod common;

use common::TempDb;
use memora::{
    domain::{
        course::ChapterDetails,
        cycle::Target,
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
        program::{CollegeGrade, Program},
        sheet::{
            Block, Figure, Font, MAX_BLOCKS, MAX_FILE_BYTES, MAX_IMAGE_BYTES, MAX_LABEL_CHARS,
            MAX_PICTURES, MAX_SPANS, Picture, Sheet, Span,
        },
        subject::{PALETTE, SubjectDetails, SubjectId},
        support::{Content, Draft, Face, Filter, Kind},
    },
    storage::Store,
    usecases::{Error, courses, profiles, sheets, subjects, supports},
};
use rusqlite::Connection;

fn pupil(store: &Store) -> (ProfileId, SubjectId) {
    let details = ProfileDetails {
        name: "Élève".into(),
        program: Some(Program::College(CollegeGrade::Troisieme)),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    let owner = profiles::create(store, details).unwrap().id;
    let details = SubjectDetails::new("Sciences", PALETTE[0]);
    let subject = subjects::create(store, &owner, details).unwrap().id;
    (owner, subject)
}

fn chunk(name: &[u8], data: &[u8]) -> Vec<u8> {
    let mut chunk = u32::try_from(data.len()).unwrap().to_be_bytes().to_vec();
    chunk.extend_from_slice(name);
    chunk.extend_from_slice(data);
    chunk.extend_from_slice(&[0; 4]);
    chunk
}

/// Structure d'un PNG ; ses pixels ne sont pas décodés par le cœur.
fn png(width: u32, height: u32, pixels: usize, extra: &[u8]) -> Vec<u8> {
    let mut header = width.to_be_bytes().to_vec();
    header.extend(height.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend(chunk(b"IHDR", &header));
    png.extend_from_slice(extra);
    png.extend(chunk(b"IDAT", &vec![7; pixels]));
    png.extend(chunk(b"IEND", &[]));
    png
}

fn picture(seed: u32) -> Picture {
    Picture::new(&png(seed, 1, 8, &[])).unwrap()
}

fn text(value: &str) -> Vec<Span> {
    vec![Span::plain(value)]
}

fn figure(seed: u32, alt: &str) -> Figure {
    Figure {
        picture: picture(seed),
        alt: alt.into(),
        caption: "Légende".into(),
    }
}

/// Une fiche avec chaque sorte de bloc et chaque mise en forme.
fn full() -> Sheet {
    Sheet {
        title: "La cellule".into(),
        blocks: vec![
            Block::Heading {
                level: 1,
                text: text("Structure"),
            },
            Block::Text(vec![
                Span::plain("Le noyau "),
                Span {
                    text: "contient".into(),
                    bold: true,
                    highlight: true,
                    font: Font::Serif,
                },
                Span {
                    text: "\nl'ADN".into(),
                    font: Font::Mono,
                    ..Span::default()
                },
            ]),
            Block::Definition {
                term: text("Membrane"),
                text: text("Enveloppe de la cellule"),
            },
            Block::Example(text("La levure")),
            Block::Illustration(figure(2, "Photo d'une cellule")),
            Block::Schema(figure(3, "Schéma de la cellule")),
            Block::Pictogram {
                name: "attention".into(),
                label: "Ne pas confondre".into(),
            },
        ],
    }
}

#[test]
fn a_sheet_is_created_edited_reordered_and_saved() {
    let db = TempDb::new("sheet-edit");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let written = sheets::create(&store, &a, &subject, full(), &[]).unwrap();
    let opened = sheets::open(&store, &a, &written.id).unwrap();
    assert_eq!((opened.version, &opened.sheet), (1, &full()));
    let body = "Structure\n\nLe noyau contient\nl'ADN\n\nMembrane : Enveloppe de la cellule\n\n\
                La levure\n\n[Photo d'une cellule] Légende\n\n[Schéma de la cellule] Légende\n\n\
                Ne pas confondre";
    let face = Face::Sheet {
        title: "La cellule".into(),
        body: body.into(),
    };
    assert_eq!(written.face, face);

    // Renvoyer la même fiche n'ajoute pas de rédaction.
    let save = |version, sheet| sheets::save(&store, &a, &written.id, version, sheet);
    assert_eq!(save(1, full()), Ok(written.clone()));

    let mut moved = full();
    assert!(moved.move_block(5, 0));
    assert!(!moved.move_block(7, 0) && !moved.move_block(0, 7));
    moved.blocks.pop();
    moved.blocks.push(Block::Text(text("Ajout")));
    assert_eq!(save(1, moved.clone()).unwrap().version, 2);
    assert_eq!(save(1, full()), Err(Error::Conflict));
    let reopened = sheets::open(&store, &a, &written.id).unwrap();
    assert_eq!((reopened.version, reopened.sheet), (2, moved));
    let first = sheets::revision(&store, &a, &written.id, 1).unwrap();
    assert_eq!(first.sheet, full());

    // La suppression des supports emporte aussi les images.
    supports::delete(&store, &a, &written.id, 2).unwrap();
    let raw = Connection::open(db.path()).unwrap();
    let left: i64 = raw
        .query_row("SELECT count(*) FROM support_parts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
}

#[test]
fn versions_share_their_pictures() {
    let db = TempDb::new("sheet-pictures");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let mut sheet = full();
    sheet.blocks.push(Block::Schema(figure(3, "Le même")));
    let id = sheets::create(&store, &a, &subject, sheet.clone(), &[])
        .unwrap()
        .id;
    sheet.title = "Autre titre".into();
    sheets::save(&store, &a, &id, 1, sheet).unwrap();
    let raw = Connection::open(db.path()).unwrap();
    let kept: i64 = raw
        .query_row("SELECT count(*) FROM support_parts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(kept, 2);
}

#[test]
fn a_transferred_sheet_keeps_its_whole_structure() {
    let (first, second) = (TempDb::new("sheet-from"), TempDb::new("sheet-to"));
    let store = Store::open(first.path()).unwrap();
    let (a, subject) = pupil(&store);
    let chapter = courses::create_chapter(&store, &a, &subject, ChapterDetails::new("Vivant"))
        .unwrap()
        .id;
    let link = Target::Chapter(chapter);
    let id = sheets::create(&store, &a, &subject, full(), &[link])
        .unwrap()
        .id;
    let file = sheets::export(&store, &a, &id).unwrap();
    // Rien du propriétaire ne part avec le fichier.
    for private in [a.as_str(), id.as_str(), subject.as_str()] {
        assert!(!file.contains(private));
    }

    let other = Store::open(second.path()).unwrap();
    let (b, subject) = pupil(&other);
    let received = sheets::import(&other, &b, &subject, file.as_bytes()).unwrap();
    assert!(received.links.is_empty());
    let opened = sheets::open(&other, &b, &received.id).unwrap();
    assert_eq!(opened.sheet, full());
    assert_eq!(sheets::export(&other, &b, &received.id).unwrap(), file);
}

#[test]
fn blocks_of_a_newer_version_are_kept_word_for_word() {
    let db = TempDb::new("sheet-newer");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let newer = [
        r#"{"type":"video", "v":1, "at": 1.00000000000000000001, "deep":{"z":1,"a":[]}}"#,
        r#"{"type":"text","v":2,"text":"autre forme"}"#,
        r#"{"type":"text","v":1,"text":[{"t":"x"}],"align":"center"}"#,
        r#"{"type":"text","v":1,"text":[{"t":"x","italic":true}]}"#,
        r#"{"type":"text","v":1,"text":[{"t":"x","font":"cursive"}]}"#,
        r#"{"type":"text","v":1,"text":[{"t":"x","size":1e400}]}"#,
        r#"{"type":"text","v":1,"text":[],"extra":1e400}"#,
    ];
    let file = format!(
        r#"{{"format":"memora.fiche","version":1,"title":"Reçue","blocks":[{}]}}"#,
        newer.join(",")
    );
    let id = sheets::import(&store, &a, &subject, file.as_bytes())
        .unwrap()
        .id;
    let mut sheet = sheets::open(&store, &a, &id).unwrap().sheet;
    let kept = |sheet: &Sheet| -> Vec<String> {
        sheet
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::Unknown(unknown) => Some(unknown.raw().to_owned()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(kept(&sheet), newer);

    // Ajouter et déplacer autour d'eux ne les touche pas.
    sheet.blocks.push(Block::Text(text("Ajout")));
    assert!(sheet.move_block(7, 0));
    sheets::save(&store, &a, &id, 1, sheet).unwrap();
    let file = sheets::export(&store, &a, &id).unwrap();
    for block in newer {
        assert!(file.contains(block), "{block}");
    }
    let html = sheets::print(&store, &a, &id).unwrap().html();
    assert!(html.contains("Bloc non pris en charge"));
}

#[test]
fn files_that_cannot_be_read_write_nothing() {
    let db = TempDb::new("sheet-refused");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let file = |version: &str, blocks: &str| {
        format!(
            r#"{{"format":"memora.fiche","version":{version},"title":"T","blocks":[{blocks}]}}"#
        )
    };
    let block = r#"{"type":"text","v":1,"text":[{"t":"x"}]}"#;
    let image = |image: &str| {
        format!(r#"{{"type":"schema","v":1,"image":{image},"alt":"a","caption":""}}"#)
    };
    let many = vec![block; MAX_BLOCKS + 1].join(",");
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let cases = [
        ("".into(), Invalid::SheetFormat),
        ("{}".into(), Invalid::SheetFormat),
        (deep.clone(), Invalid::SheetFormat),
        (file("2", block), Invalid::NewerSheet),
        (file("0", block), Invalid::SheetFormat),
        (
            file("1", block).replace("memora.fiche", "autre"),
            Invalid::SheetFormat,
        ),
        (file("1", ""), Invalid::EmptySheetBody),
        (file("1", &many), Invalid::SheetTooLarge),
        (file("1", r#"{"type":"text","v":1}"#), Invalid::SheetFormat),
        (
            file("1", r#"{"type":"text","v":0,"text":[]}"#),
            Invalid::SheetFormat,
        ),
        (
            file("1", r#"{"type":"text","v":1,"text":[{"t":" "}]}"#),
            Invalid::SheetBlock,
        ),
        (
            file("1", &image(r#"{"data":"PHN2Zz4="}"#)),
            Invalid::SheetImage,
        ),
        (
            file("1", &image(r#"{"url":"https://example.org/a.png"}"#)),
            Invalid::SheetImage,
        ),
        (file("1", &image("1")), Invalid::SheetImage),
        (" ".repeat(MAX_FILE_BYTES + 1), Invalid::SheetTooLarge),
    ];
    for (content, cause) in cases {
        let refused = sheets::import(&store, &a, &subject, content.as_bytes());
        assert_eq!(refused, Err(Error::Invalid(cause)), "{:.200}", content);
    }
    let refused = sheets::import(&store, &a, &subject, &[0xff]);
    assert_eq!(refused, Err(Error::Invalid(Invalid::SheetFormat)));
    // Un bloc inconnu très imbriqué se garde sans rien parcourir.
    let nested = file("1", &format!(r#"{{"type":"x","v":1,"d":{deep}}}"#));
    assert!(Sheet::decode(nested.as_bytes()).is_ok());
    let library = supports::library(&store, &a, Kind::Sheet, &Filter::default());
    assert_eq!(library, Ok(vec![]));
}

#[test]
fn a_typed_sheet_is_checked_and_bounded() {
    let db = TempDb::new("sheet-bounds");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let refused = |title: &str, blocks: Vec<Block>| {
        let sheet = Sheet {
            title: title.into(),
            blocks,
        };
        sheets::create(&store, &a, &subject, sheet, &[]).err()
    };
    let ok = || vec![Block::Text(text("x"))];
    let invalid = |cause| Some(Error::Invalid(cause));
    assert_eq!(refused(" ", ok()), invalid(Invalid::EmptySheetTitle));
    assert_eq!(refused("T", vec![]), invalid(Invalid::EmptySheetBody));
    assert_eq!(
        refused(&"t".repeat(201), ok()),
        invalid(Invalid::SheetTooLarge)
    );
    for block in [
        Block::Text(text("\u{200B}")),
        Block::Heading {
            level: 4,
            text: text("x"),
        },
        Block::Illustration(figure(1, " ")),
        Block::Pictogram {
            name: "Attention !".into(),
            label: "x".into(),
        },
    ] {
        assert_eq!(refused("T", vec![block]), invalid(Invalid::SheetBlock));
    }
    let pictures = vec![Block::Schema(figure(1, "a")); MAX_PICTURES + 1];
    assert_eq!(refused("T", pictures), invalid(Invalid::SheetTooLarge));
    let long = vec![Block::Text(text(&"é".repeat(110 * 1024)))];
    assert_eq!(refused("T", long), invalid(Invalid::SheetTooLarge));

    // Commandes retirées, passages de même mise en forme réunis.
    let typed = Sheet {
        title: "  Mon \u{0} titre ".into(),
        blocks: vec![Block::Text(vec![
            Span::plain("a\u{1b}\n"),
            Span::plain(""),
            Span::plain("b"),
        ])],
    };
    let id = sheets::create(&store, &a, &subject, typed, &[]).unwrap().id;
    let read = sheets::open(&store, &a, &id).unwrap().sheet;
    assert_eq!(read.title, "Mon titre");
    assert_eq!(read.blocks, [Block::Text(text("a\nb"))]);
}

#[test]
fn pictures_are_checked_and_stripped_of_their_metadata() {
    let secret = chunk(b"tEXt", b"Lieu fictif");
    let mut tagged = png(4, 4, 8, &secret);
    tagged.extend_from_slice(b"suite cachee");
    let clean = Picture::new(&tagged).unwrap();
    assert_eq!(clean.bytes(), png(4, 4, 8, &[]));
    assert_eq!(clean.mime(), "image/png");

    let segment = |marker: u8, body: &[u8]| {
        let mut segment = vec![0xff, marker];
        segment.extend(u16::try_from(body.len() + 2).unwrap().to_be_bytes());
        segment.extend_from_slice(body);
        segment
    };
    // Orientation 6 et un texte à retirer, en petit-boutiste.
    let exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0LIEU";
    let frame = segment(0xc0, &[8, 0, 2, 0, 3, 1, 1, 0x11, 0]);
    let mut jpeg = vec![0xff, 0xd8];
    jpeg.extend(segment(0xe1, exif));
    jpeg.extend(segment(0xfe, b"LIEU"));
    jpeg.extend(&frame);
    jpeg.extend(segment(0xda, &[1, 1, 0, 0, 63, 0]));
    jpeg.extend([1, 2, 0xff, 0x00, 3, 0xff, 0xd9]);
    jpeg.extend_from_slice(b"LIEU");
    let clean = Picture::new(&jpeg).unwrap();
    assert_eq!(clean.mime(), "image/jpeg");
    let bytes = clean.bytes();
    assert!(!bytes.windows(4).any(|w| w == b"LIEU"));
    assert!(bytes.windows(4).any(|w| w == [1, 2, 0xff, 0x00]));
    assert!(bytes.ends_with(&[0xff, 0xd9]));
    // Seule l'orientation reste, et une seconde lecture ne change plus rien.
    assert_eq!(&bytes[2..12], b"\xff\xe1\x00\x22Exif\0\0");
    assert_eq!(bytes[31], 6);
    assert_eq!(Picture::new(bytes), Some(clean.clone()));

    for refused in [
        b"<svg/>".to_vec(),
        b"GIF89a".to_vec(),
        png(0, 1, 8, &[]),
        png(5000, 1, 8, &[]),
        png(1, 1, MAX_IMAGE_BYTES, &[]),
        png(1, 1, 8, &chunk(b"ABCD", b"")),
        png(1, 1, 8, &[])[..30].to_vec(),
        jpeg[..20].to_vec(),
        vec![0xff, 0xd8, 0xff, 0xd9],
    ] {
        assert_eq!(Picture::new(&refused), None);
    }
}

/// La sauvegarde (#42) limite chaque enregistrement à 1 Mio.
#[test]
fn the_largest_sheet_is_saved_in_records_under_one_mebibyte() {
    let db = TempDb::new("sheet-largest");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let pixels = MAX_IMAGE_BYTES - png(1, 1, 0, &[]).len();
    let large = Figure {
        picture: Picture::new(&png(1, 1, pixels, &[])).unwrap(),
        alt: "a".into(),
        caption: String::new(),
    };
    let sheet = Sheet {
        title: "T".into(),
        blocks: vec![
            Block::Text(text(&"\"".repeat(95 * 1024))),
            Block::Schema(large),
        ],
    };
    let id = sheets::create(&store, &a, &subject, sheet.clone(), &[])
        .unwrap()
        .id;
    assert_eq!(sheets::open(&store, &a, &id).unwrap().sheet, sheet);
    let raw = Connection::open(db.path()).unwrap();
    for query in [
        "SELECT json_array(support_id, version, front, back, blocks) FROM support_versions",
        "SELECT json_array(support_id, number, data) FROM support_parts",
    ] {
        let line: String = raw.query_row(query, [], |r| r.get(0)).unwrap();
        assert!(line.len() < 1024 * 1024 - 1024, "{}", line.len());
    }
}

#[test]
fn a_plain_sheet_stays_readable_and_nothing_flattens_blocks() {
    let db = TempDb::new("sheet-plain");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let plain = |title: &str, body: &str| Content::Sheet {
        title: title.into(),
        body: body.into(),
    };
    let draft = Draft {
        subject_id: subject.clone(),
        deck_id: None,
        content: plain("Ancienne", "Ligne 1\n\n  Ligne 2"),
        links: vec![],
    };
    let old = supports::create(&store, &a, draft).unwrap();
    let opened = sheets::open(&store, &a, &old.id).unwrap();
    let sheet = Sheet::from_plain("Ancienne", "Ligne 1\n\n  Ligne 2");
    assert_eq!(opened.sheet, sheet);
    // L'ouvrir et l'enregistrer telle quelle ne réécrit rien.
    assert_eq!(
        sheets::save(&store, &a, &old.id, 1, sheet.clone()),
        Ok(old.clone())
    );

    let mut blocks = sheet;
    blocks.blocks.push(Block::Schema(figure(1, "Ajouté")));
    let saved = sheets::save(&store, &a, &old.id, 1, blocks.clone()).unwrap();
    let history = supports::history(&store, &a, &old.id).unwrap();
    assert_eq!((history.len(), &history[0].face), (2, &old.face));

    let flattened = supports::edit(&store, &a, &old.id, 2, plain("Ancienne", "Texte"));
    assert_eq!(flattened, Err(Error::Invalid(Invalid::StructuredSheet)));
    let Face::Sheet { title, body } = &saved.face else {
        panic!("une fiche");
    };
    let same = supports::edit(&store, &a, &old.id, 2, plain(title, body));
    assert_eq!(same, Ok(saved.clone()));
    assert_eq!(sheets::open(&store, &a, &old.id).unwrap().sheet, blocks);
}

/// Une impression réelle reste à vérifier avec l'écran (#38) : ce test tient ce que
/// le cœur lui remet.
#[test]
fn a_long_sheet_prints_unbroken_figures_and_no_control() {
    let db = TempDb::new("sheet-print");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let mut sheet = full();
    for index in 0..60 {
        sheet
            .blocks
            .push(Block::Text(text(&"Une ligne. ".repeat(40))));
        if index % 10 == 0 {
            sheet
                .blocks
                .push(Block::Schema(figure(index + 1, "Schéma")));
        }
    }
    let id = sheets::create(&store, &a, &subject, sheet, &[]).unwrap().id;
    let page = sheets::print(&store, &a, &id).unwrap();
    for part in &page.parts {
        let drawn = matches!(
            part.block,
            Block::Illustration(_) | Block::Schema(_) | Block::Pictogram { .. }
        );
        assert_eq!(part.unbreakable, drawn);
    }
    let html = page.html();
    assert!(html.contains("figure { margin: 1em 0; break-inside: avoid;"));
    assert!(html.contains("max-height: 220mm"));
    assert_eq!(
        html.matches("<figure><img src=\"data:image/png;base64,")
            .count(),
        8
    );
    assert_eq!(html.matches("</figure>").count(), 8);
    for control in [
        "<button",
        "<input",
        "<select",
        "<textarea",
        "<script",
        "<a ",
        "contenteditable",
    ] {
        assert!(!html.contains(control), "{control}");
    }
    assert!(html.contains("<mark><strong><span class=\"serif\">contient</span></strong></mark>"));
    assert!(html.contains("⚠ Ne pas confondre"));
}

#[test]
fn typed_text_never_becomes_markup() {
    const PAYLOAD: &str = "\"'><script>alert(1)</script>&";
    let mut figure = figure(1, PAYLOAD);
    figure.caption = PAYLOAD.into();
    let sheet = Sheet {
        title: PAYLOAD.into(),
        blocks: vec![
            Block::Heading {
                level: 2,
                text: text(PAYLOAD),
            },
            Block::Definition {
                term: text(PAYLOAD),
                text: text(PAYLOAD),
            },
            Block::Illustration(figure),
            Block::Pictogram {
                name: "autre".into(),
                label: PAYLOAD.into(),
            },
        ],
    };
    let html = memora::domain::print::Page::new(sheet).html();
    assert!(!html.contains("<script"));
    assert!(!html.contains("\"'>"));
    assert_eq!(html.matches("&quot;&#39;&gt;&lt;script&gt;").count(), 8);
}

#[test]
fn another_profile_reaches_no_sheet() {
    let db = TempDb::new("sheet-isolation");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let (b, _) = pupil(&store);
    let id = sheets::create(&store, &a, &subject, full(), &[])
        .unwrap()
        .id;
    let missing = Some(Error::NotFound);
    assert_eq!(sheets::open(&store, &b, &id).err(), missing);
    assert_eq!(sheets::revision(&store, &b, &id, 1).err(), missing);
    assert_eq!(sheets::save(&store, &b, &id, 1, full()).err(), missing);
    assert_eq!(sheets::export(&store, &b, &id).err(), missing);
    assert_eq!(sheets::print(&store, &b, &id).err(), missing);
    assert_eq!(
        sheets::create(&store, &b, &subject, full(), &[]).err(),
        missing
    );
    let file = sheets::export(&store, &a, &id).unwrap();
    assert_eq!(
        sheets::import(&store, &b, &subject, file.as_bytes()).err(),
        missing
    );
    assert_eq!(sheets::open(&store, &a, &id).unwrap().sheet, full());
}

#[test]
fn sheets_are_kept_after_reopening_the_app() {
    let db = TempDb::new("sheet-reopen");
    let (a, id) = {
        let store = Store::open(db.path()).unwrap();
        let (a, subject) = pupil(&store);
        let id = sheets::create(&store, &a, &subject, full(), &[])
            .unwrap()
            .id;
        (a, id)
    };
    let store = Store::open(db.path()).unwrap();
    assert_eq!(sheets::open(&store, &a, &id).unwrap().sheet, full());
}

/// Un bloc plus récent peut porter l'image la plus grande, à côté d'un long texte.
#[test]
fn a_newer_block_with_a_large_picture_transfers() {
    let db = TempDb::new("sheet-newer-picture");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let newer = format!(
        r#"{{"type":"schema","v":2,"image":{{"data":"{}"}}}}"#,
        "A".repeat(MAX_IMAGE_BYTES / 3 * 4)
    );
    let file = format!(
        r#"{{"format":"memora.fiche","version":1,"title":"T","blocks":[{{"type":"text","v":1,"text":[{{"t":"{}"}}]}},{newer}]}}"#,
        "x".repeat(190 * 1024)
    );
    let id = sheets::import(&store, &a, &subject, file.as_bytes())
        .unwrap()
        .id;
    let exported = sheets::export(&store, &a, &id).unwrap();
    assert!(exported.contains(&newer));
    assert_eq!(
        Sheet::decode(exported.as_bytes()),
        Sheet::decode(file.as_bytes())
    );
    let raw = Connection::open(db.path()).unwrap();
    for query in [
        "SELECT json_array(support_id, version, front, back, blocks) FROM support_versions",
        "SELECT json_array(support_id, number, data) FROM support_parts",
    ] {
        let line: String = raw.query_row(query, [], |r| r.get(0)).unwrap();
        assert!(line.len() < 1024 * 1024, "{}", line.len());
    }
    let huge = file.replace("AAAA", "AAAAAAAAAAAAAAAA");
    let refused = sheets::import(&store, &a, &subject, huge.as_bytes());
    assert_eq!(refused, Err(Error::Invalid(Invalid::SheetTooLarge)));
}

/// L'orientation réécrite allonge de quelques octets un EXIF très court.
#[test]
fn a_cleaned_picture_is_always_readable_again() {
    let jpeg = |scan: usize| {
        let mut jpeg = vec![0xff, 0xd8];
        // EXIF sans le pointeur de répertoire suivant : 32 octets de segment.
        jpeg.extend(b"\xff\xe1\x00\x1eExif\0\0MM\0*\0\0\0\x08\0\x01");
        jpeg.extend(b"\x01\x12\0\x03\0\0\0\x01\0\x06\0\0");
        jpeg.extend(b"\xff\xc0\x00\x0b\x08\x00\x01\x00\x01\x01\x01\x11\x00");
        jpeg.extend(b"\xff\xda\x00\x08\x01\x01\x00\x00\x3f\x00");
        jpeg.extend(vec![1; scan]);
        jpeg.extend(b"\xff\xd9");
        jpeg
    };
    let empty = jpeg(0).len();
    for size in (MAX_IMAGE_BYTES - 16)..=MAX_IMAGE_BYTES {
        if let Some(picture) = Picture::new(&jpeg(size - empty)) {
            assert_eq!(Picture::new(picture.bytes()), Some(picture), "{size}");
        }
    }
    assert!(Picture::new(&jpeg(1000)).is_some());
    assert_eq!(Picture::new(&jpeg(MAX_IMAGE_BYTES - empty)), None);
}

/// Sans borne, une légende ou un libellé dépasserait la page qui doit le garder.
#[test]
fn labels_of_unbreakable_blocks_are_bounded() {
    let long = "é".repeat(MAX_LABEL_CHARS + 1);
    let mut captioned = figure(1, "a");
    captioned.caption = long.clone();
    for block in [
        Block::Schema(figure(1, &long)),
        Block::Schema(captioned),
        Block::Pictogram {
            name: "idee".into(),
            label: long.clone(),
        },
    ] {
        let sheet = Sheet {
            title: "T".into(),
            blocks: vec![block],
        };
        assert_eq!(sheet.normalized(), Err(Invalid::SheetTooLarge));
    }
}

/// Choix provisoire : au-delà des bornes, une ancienne fiche reste en texte simple.
#[test]
fn a_very_long_plain_sheet_stays_readable_and_editable_as_text() {
    let db = TempDb::new("sheet-long");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let plain = |body: String| Content::Sheet {
        title: "t".repeat(201),
        body,
    };
    let draft = Draft {
        subject_id: subject,
        deck_id: None,
        content: plain("x".repeat(240 * 1024)),
        links: vec![],
    };
    let id = supports::create(&store, &a, draft).unwrap().id;
    let opened = sheets::open(&store, &a, &id).unwrap();
    let refused = Some(Error::Invalid(Invalid::SheetTooLarge));
    assert_eq!(
        sheets::save(&store, &a, &id, 1, opened.sheet).err(),
        refused
    );
    assert_eq!(sheets::export(&store, &a, &id).err(), refused);
    assert!(supports::edit(&store, &a, &id, 1, plain("Court".into())).is_ok());
}

/// Anciens retours chariot et sauts de page : ouvrir puis enregistrer ne réécrit rien.
#[test]
fn saving_an_untouched_plain_sheet_keeps_its_line_ends() {
    let db = TempDb::new("sheet-crlf");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let draft = Draft {
        subject_id: subject,
        deck_id: None,
        content: Content::Sheet {
            title: "T".into(),
            body: "a\r\nb\u{c}c".into(),
        },
        links: vec![],
    };
    let old = supports::create(&store, &a, draft).unwrap();
    let opened = sheets::open(&store, &a, &old.id).unwrap();
    assert_eq!(sheets::save(&store, &a, &old.id, 1, opened.sheet), Ok(old));
}

/// Un fichier reçu ne doit coûter ni des minutes ni des centaines de Mio.
#[test]
fn hostile_pictures_and_texts_are_refused_or_read_quickly() {
    let segment = |marker: u8, body: &[u8]| {
        let mut segment = vec![0xff, marker];
        segment.extend(u16::try_from(body.len() + 2).unwrap().to_be_bytes());
        segment.extend_from_slice(body);
        segment
    };
    // Des milliers d'EXIF annonçant chacun 65 535 entrées absentes.
    let mut jpeg = vec![0xff, 0xd8];
    for _ in 0..30_000 {
        jpeg.extend(segment(0xe1, b"Exif\0\0MM\0*\0\0\0\x08\xff\xff"));
    }
    // Des segments d'extension et réservés, qui peuvent porter n'importe quoi.
    jpeg.extend(segment(0xf0, b"LIEU"));
    jpeg.extend(segment(0x02, b"LIEU"));
    jpeg.extend(segment(0xc0, &[8, 0, 1, 0, 1, 1, 1, 0x11, 0]));
    jpeg.extend(segment(0xda, &[1, 1, 0, 0, 63, 0]));
    jpeg.extend([1, 0xff, 0xd9]);
    let start = std::time::Instant::now();
    let clean = Picture::new(&jpeg).unwrap();
    assert!(start.elapsed().as_secs() < 10);
    assert!(!clean.bytes().windows(4).any(|w| w == b"LIEU"));

    let file = |spans: String| {
        format!(
            r#"{{"format":"memora.fiche","version":1,"title":"T","blocks":[{{"type":"text","v":1,"text":[{spans}]}}]}}"#
        )
    };
    let spans = |count: usize| vec![r#"{"t":"x"}"#; count].join(",");
    assert!(Sheet::decode(file(spans(MAX_SPANS)).as_bytes()).is_ok());
    for refused in [spans(MAX_SPANS + 1), spans(1_000_000)] {
        assert_eq!(
            Sheet::decode(file(refused).as_bytes()),
            Err(Invalid::SheetTooLarge)
        );
    }
    let typed = Sheet {
        title: "T".into(),
        blocks: (0..=MAX_SPANS / 10)
            .take(MAX_BLOCKS)
            .map(|_| {
                Block::Text(
                    (0..11)
                        .map(|i| Span {
                            bold: i % 2 == 0,
                            ..Span::plain("x")
                        })
                        .collect(),
                )
            })
            .collect(),
    };
    assert_eq!(typed.normalized(), Err(Invalid::SheetTooLarge));
}

/// Un bloc gardé tel quel ne compte aucun passage, ni à la lecture ni à l'écriture.
#[test]
fn a_kept_block_never_makes_a_saved_sheet_unreadable() {
    let db = TempDb::new("sheet-budget");
    let store = Store::open(db.path()).unwrap();
    let (a, subject) = pupil(&store);
    let kept = vec![r#"{"t":"x","i":true}"#; 100].join(",");
    let file = format!(
        r#"{{"format":"memora.fiche","version":1,"title":"T","blocks":[{{"type":"text","v":1,"text":[{kept}]}}]}}"#
    );
    let id = sheets::import(&store, &a, &subject, file.as_bytes())
        .unwrap()
        .id;
    let mut sheet = sheets::open(&store, &a, &id).unwrap().sheet;
    let spans: Vec<Span> = (0..500)
        .map(|i| Span {
            bold: i % 2 == 0,
            ..Span::plain("x")
        })
        .collect();
    sheet
        .blocks
        .extend(std::iter::repeat_n(Block::Text(spans), MAX_SPANS / 500));
    sheets::save(&store, &a, &id, 1, sheet.clone()).unwrap();
    assert_eq!(sheets::open(&store, &a, &id).unwrap().sheet, sheet);
    assert!(sheets::export(&store, &a, &id).is_ok());
}
