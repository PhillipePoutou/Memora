use memora::school::{
    FakeSource, Read, ReadError, Reading, SchoolSource, Unavailable, Unavailable::*,
};
use std::time::Duration;

const FROM: &str = "2030-01-01";
const TO: &str = "2030-01-31";

/// Résume les sept lectures : nombre d'éléments, indisponibilité ou erreur.
fn read_all(source: &impl SchoolSource) -> [Result<Result<usize, Unavailable>, ReadError>; 7] {
    fn shape<T>(read: Read<T>) -> Result<Result<usize, Unavailable>, ReadError> {
        read.map(|r| match r {
            Reading::Available(items) => Ok(items.len()),
            Reading::Unavailable(why) => Err(why),
        })
    }
    [
        shape(source.subjects()),
        shape(source.lessons(FROM, TO)),
        shape(source.homework(FROM, TO)),
        shape(source.tests(FROM, TO)),
        shape(source.grades(FROM, TO)),
        shape(source.averages()),
        shape(source.teacher_absences(FROM, TO)),
    ]
}

#[test]
fn without_provider_every_field_is_left_to_manual_entry() {
    assert_eq!(read_all(&None::<FakeSource>), [Ok(Err(NoProvider)); 7]);
}

#[test]
fn a_configured_provider_is_read_through_the_option() {
    let demo = FakeSource::demo();
    let expected = [
        Ok(Ok(1)),
        Ok(Ok(3)),
        Ok(Ok(1)),
        Ok(Ok(1)),
        Ok(Ok(1)),
        Ok(Err(NotShared)),
        Ok(Ok(1)),
    ];
    assert_eq!(read_all(&demo), expected);
    assert_eq!(read_all(&Some(demo)), expected);
}

#[test]
fn empty_unavailable_and_failed_reads_stay_distinct() {
    let mut fake = FakeSource::demo();
    fake.homework = Ok(Reading::Available(vec![]));
    fake.grades = Ok(Reading::Unavailable(NotSupported));
    for error in [
        ReadError::Transient {
            retry_after: Some(Duration::from_secs(60)),
        },
        ReadError::Transient { retry_after: None },
        ReadError::Unauthorized,
        ReadError::Incompatible,
    ] {
        fake.tests = Err(error);
        let read = read_all(&fake);
        assert_eq!(read[2], Ok(Ok(0)));
        assert_eq!(read[3], Err(error));
        assert_eq!(read[4], Ok(Err(NotSupported)));
        // L'échec d'un champ n'empêche pas de lire les autres.
        assert_eq!(read[1], Ok(Ok(3)));
    }
}

#[test]
fn range_is_inclusive_and_cancellation_can_be_unknown() {
    let fake = FakeSource::demo();
    let Ok(Reading::Available(lessons)) = fake.lessons("2030-01-08", "2030-01-09") else {
        panic!("cours attendus");
    };
    let cancelled: Vec<_> = lessons.iter().map(|l| l.cancelled).collect();
    assert_eq!(cancelled, [Some(true), None]);
    assert_eq!(
        fake.lessons("2030-02-01", "2030-02-28"),
        Ok(Reading::Available(vec![]))
    );
}
