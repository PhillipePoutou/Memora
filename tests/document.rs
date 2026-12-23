//! Documents privés sur l'appareil (MJ-IA-001). Données fictives seulement.
mod common;
#[path = "common/pictures.rs"]
mod pictures;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use common::TempDb;
use image::{ImageFormat, Rgb, RgbImage};
use memora::{
    domain::{
        document::{
            Change, Document, DocumentId, MAX_MASKS, MAX_PAGES, NewPage, PageEdit, PageId,
            Standing, Zone,
        },
        preferences::Preferences,
        profile::{Invalid, ProfileDetails, ProfileId},
    },
    storage::{Store, StoreError},
    usecases::{Error, documents, profiles},
};
use pictures::{encoded, page, pixels};

const NOW: i64 = 1_797_854_400;

fn pupil(store: &Store, name: &str) -> ProfileId {
    let details = ProfileDetails {
        name: name.into(),
        program: Some(memora::domain::program::Program::Lycee {
            grade: memora::domain::program::LyceeGrade::Terminale,
            track: None,
            specialties: Vec::new(),
        }),
        establishment: None,
        time_zone: "Europe/Paris".parse().unwrap(),
        preferences: Preferences::default(),
    };
    profiles::create(store, details).unwrap().id
}

fn new_page(shade: u8) -> NewPage {
    NewPage::new(&page(shade)).unwrap()
}

fn zone(x: u32, y: u32, w: u32, h: u32) -> Zone {
    Zone { x, y, w, h }
}

fn change(
    store: &Store,
    owner: &ProfileId,
    document: &Document,
    change: Change,
) -> Result<Document, Error<StoreError>> {
    documents::change(store, owner, &document.id, document.version, change, NOW)
}

fn ids(document: &Document) -> Vec<PageId> {
    document.pages.iter().map(|page| page.id.clone()).collect()
}

#[test]
fn pages_keep_the_order_chosen_by_the_student() {
    let db = TempDb::new("document-order");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "A");
    let pages = [new_page(1), new_page(2), new_page(3)];
    let created = documents::create(&store, &owner, Some("  Copie  "), &pages).unwrap();
    assert_eq!(created.title.as_deref(), Some("Copie"));
    let [a, b, c] = ids(&created).try_into().unwrap();

    let order = vec![c.clone(), a.clone(), b.clone()];
    let moved = change(&store, &owner, &created, Change::Order(order.clone())).unwrap();
    assert_eq!(ids(&moved), order);
    // La même demande ne change rien, une version dépassée est refusée.
    let again = change(&store, &owner, &moved, Change::Order(order.clone())).unwrap();
    assert_eq!(again, moved);
    let stale = change(&store, &owner, &created, Change::Remove(a.clone()));
    assert_eq!(stale, Err(Error::Conflict));
    for wrong in [
        vec![a.clone(), b.clone()],
        vec![a.clone(), a.clone(), b.clone()],
        vec![a.clone(), b.clone(), PageId::new("x")],
    ] {
        let refused = change(&store, &owner, &moved, Change::Order(wrong));
        assert_eq!(refused, Err(Error::Invalid(Invalid::PageOrder)));
    }

    let more = change(&store, &owner, &moved, Change::Add(vec![new_page(4)])).unwrap();
    assert_eq!(ids(&more)[..3], order);
    let fewer = change(&store, &owner, &more, Change::Remove(a.clone())).unwrap();
    assert_eq!(ids(&fewer), [c, b, ids(&more)[3].clone()]);
    drop(store);
    let store = Store::open(db.path()).unwrap();
    assert_eq!(documents::open(&store, &owner, &created.id), Ok(fewer));
}

#[test]
fn format_size_and_number_of_pages_are_checked() {
    let refused = Err(Invalid::DocumentPicture);
    let whole = page(9);
    let huge = RgbImage::from_pixel(4097, 1, Rgb([0; 3]));
    for bad in [
        &b""[..],
        b"%PDF-1.7",
        b"GIF89a......",
        &whole[..whole.len() - 20],
        &encoded(huge, ImageFormat::Png),
        &vec![0; 800 * 1024],
    ] {
        assert_eq!(NewPage::new(bad), refused);
    }
    // Structure correcte, pixels indéchiffrables.
    let mut damaged = whole.clone();
    let at = damaged.windows(4).position(|w| w == b"IDAT").unwrap() + 6;
    damaged[at..at + 8].fill(0xff);
    assert_eq!(NewPage::new(&damaged), refused);

    let db = TempDb::new("document-bounds");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "A");
    let create = |count: usize| {
        let pages = vec![new_page(1); count];
        documents::create(&store, &owner, None, &pages)
    };
    assert_eq!(create(0), Err(Error::Invalid(Invalid::NoPage)));
    let many = Err(Error::Invalid(Invalid::TooManyPages));
    assert_eq!(create(MAX_PAGES + 1), many);
    let full = create(MAX_PAGES).unwrap();
    let added = change(&store, &owner, &full, Change::Add(vec![new_page(1)]));
    assert_eq!(added, many);
    let long = Some("é".repeat(201));
    let titled = change(&store, &owner, &full, Change::Title(long));
    assert_eq!(titled, Err(Error::Invalid(Invalid::DocumentTitle)));

    let single = create(1).unwrap();
    let last = change(
        &store,
        &owner,
        &single,
        Change::Remove(ids(&single).remove(0)),
    );
    assert_eq!(last, Err(Error::Invalid(Invalid::NoPage)));
}

/// Le nom est écrit en rouge vif : aucun pixel n'en reste dans la copie à envoyer.
#[test]
fn masks_and_crop_are_burnt_into_the_outgoing_copy_only() {
    let name = zone(8, 8, 24, 8);
    let drawing = RgbImage::from_fn(80, 60, |x, y| {
        let inside = (8..32).contains(&x) && (8..16).contains(&y);
        Rgb(if inside { [255, 0, 0] } else { [255; 3] })
    });
    let source = encoded(drawing, ImageFormat::Png);
    let db = TempDb::new("document-mask");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "A");
    let new = NewPage::new(&source).unwrap();
    let document = documents::create(&store, &owner, None, &[new]).unwrap();
    let id = ids(&document).remove(0);
    let red = |bytes: &[u8]| {
        (pixels(bytes).pixels())
            .filter(|p| p[0] > 100 && p[1] < 90)
            .count()
    };
    let plain = documents::redacted(&store, &owner, &document.id, &id).unwrap();
    assert!(red(plain.bytes()) > 0);

    let edit = PageEdit {
        crop: Some(zone(0, 0, 40, 30)),
        masks: vec![name],
    };
    let edited = change(&store, &owner, &document, Change::Edit(id.clone(), edit)).unwrap();
    let sent = documents::redacted(&store, &owner, &edited.id, &id).unwrap();
    assert_eq!(red(sent.bytes()), 0);
    let shown = pixels(sent.bytes());
    assert_eq!(shown.dimensions(), (40, 30));
    assert!(shown.get_pixel(20, 12)[0] < 30);
    assert!(shown.get_pixel(38, 28)[0] > 225);
    // Toujours les mêmes octets, et l'original intact.
    let again = documents::redacted(&store, &owner, &edited.id, &id).unwrap();
    assert_eq!(again, sent);
    let original = documents::original(&store, &owner, &edited.id, &id).unwrap();
    assert!(red(original.bytes()) > 0);

    for bad in [
        zone(0, 0, 81, 1),
        zone(79, 59, 2, 1),
        zone(3, 3, 0, 3),
        zone(u32::MAX, 0, 1, 1),
    ] {
        let edit = PageEdit {
            crop: None,
            masks: vec![bad],
        };
        let refused = change(&store, &owner, &edited, Change::Edit(id.clone(), edit));
        assert_eq!(refused, Err(Error::Invalid(Invalid::PageZone)));
    }
    let edit = PageEdit {
        crop: None,
        masks: vec![name; MAX_MASKS + 1],
    };
    let refused = change(&store, &owner, &edited, Change::Edit(id, edit));
    assert_eq!(refused, Err(Error::Invalid(Invalid::PageZone)));
}

/// JPEG couché : l'élève place ses zones sur la page droite, et rien de l'EXIF ne part.
#[test]
fn a_rotated_photo_is_straightened_and_loses_its_metadata() {
    // Moitié gauche rouge : une fois tournée d'un quart de tour, c'est le haut.
    let drawing = RgbImage::from_fn(64, 32, |x, _| {
        Rgb(if x < 32 { [255, 0, 0] } else { [255; 3] })
    });
    let jpeg = encoded(drawing, ImageFormat::Jpeg);
    let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0".to_vec();
    exif.extend_from_slice(b"\0\0\0\0ZZLIEU ZZAPPAREIL");
    let mut photo = b"\xff\xd8\xff\xe1".to_vec();
    photo.extend_from_slice(&u16::try_from(exif.len() + 2).unwrap().to_be_bytes());
    photo.extend_from_slice(&exif);
    photo.extend_from_slice(&jpeg[2..]);

    let db = TempDb::new("document-exif");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "A");
    let new = NewPage::new(&photo).unwrap();
    let document = documents::create(&store, &owner, None, &[new]).unwrap();
    let page = &document.pages[0];
    assert_eq!((page.width, page.height), (32, 64));
    let edit = PageEdit {
        crop: None,
        masks: vec![zone(0, 0, 32, 32)],
    };
    let edited = change(
        &store,
        &owner,
        &document,
        Change::Edit(page.id.clone(), edit),
    )
    .unwrap();
    let sent = documents::redacted(&store, &owner, &edited.id, &page.id).unwrap();
    let shown = pixels(sent.bytes());
    assert_eq!(shown.dimensions(), (32, 64));
    assert!(shown.pixels().all(|p| p[0] < 100 || p[1] > 100));
    let original = documents::original(&store, &owner, &edited.id, &page.id).unwrap();
    for kept in [original.bytes(), sent.bytes()] {
        assert!(!kept.windows(2).any(|w| w == b"ZZ"));
    }
    assert!(!sent.bytes().windows(4).any(|w| w == b"Exif"));
}

#[test]
fn a_text_written_by_hand_needs_no_service() {
    let db = TempDb::new("document-text");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "A");
    let pages = [new_page(1), new_page(2)];
    let document = documents::create(&store, &owner, None, &pages).unwrap();
    let id = &document.id;
    let [a, b] = ids(&document).try_into().unwrap();
    let write =
        |version, pages: &[(PageId, String)]| documents::write(&store, &owner, id, version, pages);
    let empty = documents::texts(&store, &owner, id).unwrap();
    assert_eq!(empty.standing(), Standing::Empty);
    let nothing = write(0, &[(a.clone(), " \n".into())]);
    assert_eq!(nothing, Err(Error::Invalid(Invalid::EmptyTranscript)));
    let long = write(0, &[(a.clone(), "a".repeat(200 * 1024 + 1))]);
    assert_eq!(long, Err(Error::Invalid(Invalid::TranscriptTooLong)));
    let stranger = write(0, &[(PageId::new("x"), "a".into())]);
    assert_eq!(stranger, Err(Error::NotFound));

    let saved = write(0, &[(a.clone(), "Un".into()), (b.clone(), "Deux".into())]).unwrap();
    assert_eq!(saved.standing(), Standing::Verified);
    assert_eq!(write(0, &[(a.clone(), "x".into())]), Err(Error::Conflict));

    // Le titre ne change rien au texte ; une page retirée emporte le sien.
    let titled = change(&store, &owner, &document, Change::Title(Some("T".into()))).unwrap();
    let kept = documents::texts(&store, &owner, id).unwrap();
    assert_eq!(kept.standing(), Standing::Verified);
    let fewer = change(&store, &owner, &titled, Change::Remove(a)).unwrap();
    let left = documents::texts(&store, &owner, id).unwrap();
    assert_eq!(left.standing(), Standing::ToVerify);
    let passages = left.written.unwrap().passages;
    assert_eq!(passages.len(), 1);
    assert_eq!(passages[0].text.as_untrusted(), "Deux");
    // Le texte de la dernière page qui en avait un disparaît avec elle.
    let more = change(&store, &owner, &fewer, Change::Add(vec![new_page(3)])).unwrap();
    change(&store, &owner, &more, Change::Remove(b)).unwrap();
    assert_eq!(documents::texts(&store, &owner, id), Ok(empty));
}

/// T16 : chaque opération de B sur le document de A répond comme pour un absent.
#[test]
fn t16_another_profile_reaches_no_document_and_the_owner_can_delete_it() {
    let db = TempDb::new("document-owner");
    let store = Store::open(db.path()).unwrap();
    let (a, b) = (pupil(&store, "A"), pupil(&store, "B"));
    let mine = documents::create(&store, &a, Some("Privé"), &[new_page(1)]).unwrap();
    let theirs = documents::create(&store, &b, None, &[new_page(2)]).unwrap();
    let page = &mine.pages[0].id;
    documents::write(&store, &a, &mine.id, 0, &[(page.clone(), "Privé".into())]).unwrap();
    let texts = documents::texts(&store, &a, &mine.id);

    assert_eq!(documents::list(&store, &b), Ok(vec![theirs.clone()]));
    let unknown = DocumentId::new("inconnu");
    for id in [&mine.id, &unknown] {
        assert_eq!(documents::open(&store, &b, id), Err(Error::NotFound));
        assert_eq!(documents::texts(&store, &b, id), Err(Error::NotFound));
        assert_eq!(
            documents::original(&store, &b, id, page),
            Err(Error::NotFound)
        );
        assert_eq!(
            documents::redacted(&store, &b, id, page),
            Err(Error::NotFound)
        );
        assert_eq!(documents::delete(&store, &b, id, NOW), Err(Error::NotFound));
        let text = [(page.clone(), "Pris".to_owned())];
        for version in [0, 1, 9] {
            let written = documents::write(&store, &b, id, version, &text);
            assert_eq!(written, Err(Error::NotFound));
            for asked in [
                Change::Title(None),
                Change::Add(vec![new_page(3)]),
                Change::Remove(page.clone()),
                Change::Order(vec![page.clone()]),
                Change::Edit(page.clone(), PageEdit::default()),
            ] {
                let changed = documents::change(&store, &b, id, version, asked, NOW);
                assert_eq!(changed, Err(Error::NotFound));
            }
        }
    }
    // Page de A demandée à travers un document de B.
    for read in [documents::original, documents::redacted] {
        assert_eq!(read(&store, &b, &theirs.id, page), Err(Error::NotFound));
    }
    let taken = change(&store, &b, &theirs, Change::Remove(page.clone()));
    assert_eq!(taken, Err(Error::NotFound));
    let nobody = ProfileId::new("personne");
    let created = documents::create(&store, &nobody, None, &[new_page(1)]);
    assert_eq!(created, Err(Error::NotFound));

    assert_eq!(documents::open(&store, &a, &mine.id), Ok(mine.clone()));
    assert_eq!(documents::texts(&store, &a, &mine.id), texts);
    documents::delete(&store, &a, &mine.id, NOW).unwrap();
    assert_eq!(documents::open(&store, &a, &mine.id), Err(Error::NotFound));
    assert_eq!(documents::list(&store, &b), Ok(vec![theirs]));
}

/// Ni ligne ni octet : le fichier de la base est relu en entier.
#[test]
fn a_deleted_document_leaves_nothing_in_the_file() {
    let db = TempDb::new("document-erased");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "A");
    let mut seed = 7_u32;
    let noise = RgbImage::from_fn(120, 120, |_, _| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        Rgb([(seed >> 8) as u8, (seed >> 16) as u8, (seed >> 24) as u8])
    });
    let source = encoded(noise, ImageFormat::Png);
    let new = NewPage::new(&source).unwrap();
    let document = documents::create(&store, &owner, Some("ZZTITRE"), &[new]).unwrap();
    let page = document.pages[0].id.clone();
    let text = "ZZTEXTE ".repeat(3000);
    documents::write(&store, &owner, &document.id, 0, &[(page.clone(), text)]).unwrap();
    let kept = documents::original(&store, &owner, &document.id, &page).unwrap();
    let data = STANDARD.encode(kept.bytes());
    // Des morceaux pris partout, assez courts pour tenir dans une page de la base.
    let mut marks: Vec<&str> = (0..data.len() - 40)
        .step_by(1500)
        .map(|at| &data[at..at + 40])
        .collect();
    marks.extend(["ZZTITRE", "ZZTEXTE", document.id.as_str()]);
    let found = || {
        let file = std::fs::read(db.path()).unwrap();
        let has = |mark: &&&str| file.windows(mark.len()).any(|w| w == mark.as_bytes());
        marks.iter().filter(has).count()
    };
    assert!(found() > marks.len() / 2);
    documents::delete(&store, &owner, &document.id, NOW).unwrap();
    assert_eq!(found(), 0);
    // Aucun fichier à côté : ni copie de travail, ni journal.
    let folder = db.path().parent().unwrap().to_owned();
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 1);
}

/// Une copie trop lourde est réduite, et une page transparente devient blanche.
#[test]
fn a_heavy_or_transparent_page_stays_masked() {
    let mut seed = 7_u32;
    // Grain serré, discret pour l'original mais lourd une fois réencodé.
    let heavy = RgbImage::from_fn(1400, 1200, |_, _| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        Rgb([if seed >> 30 == 0 { 0 } else { 255 }; 3])
    });
    let grey = image::DynamicImage::ImageRgb8(heavy).to_luma8();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 20)
        .encode_image(&grey)
        .unwrap();
    let clear = image::RgbaImage::from_pixel(80, 60, image::Rgba([0, 0, 0, 0]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(clear)
        .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
        .unwrap();

    let db = TempDb::new("document-heavy");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "A");
    let pages = [&jpeg, &png].map(|bytes| NewPage::new(bytes).unwrap());
    let mut document = documents::create(&store, &owner, None, &pages).unwrap();
    for id in ids(&document) {
        let page = document.pages.iter().find(|p| p.id == id).unwrap();
        let edit = PageEdit {
            crop: None,
            masks: vec![zone(0, 0, page.width / 8, page.height)],
        };
        document = change(&store, &owner, &document, Change::Edit(id, edit)).unwrap();
    }
    let sent = |at: usize| {
        let page = &document.pages[at].id;
        let copy = documents::redacted(&store, &owner, &document.id, page).unwrap();
        pixels(copy.bytes())
    };
    let small = sent(0);
    assert!(small.width() < 1400, "{}", small.width());
    let hidden = small.width() / 8 - 16;
    assert!((small.enumerate_pixels()).all(|(x, _, p)| x >= hidden || p[0] < 30));
    let flat = sent(1);
    assert!(flat.get_pixel(4, 30)[0] < 30 && flat.get_pixel(70, 30)[0] > 225);
}

/// Ce que l'élève écrit reste hors des mises au point.
#[test]
fn a_title_never_shows_in_debug() {
    let db = TempDb::new("document-debug");
    let store = Store::open(db.path()).unwrap();
    let owner = pupil(&store, "A");
    let document = documents::create(&store, &owner, Some("ZZNOM"), &[new_page(1)]).unwrap();
    let change = Change::Title(Some("ZZNOM".into()));
    assert!(!format!("{document:?} {change:?}").contains("ZZNOM"));
}
