//! Sons facultatifs (#37). Les écrans passent par [`play`] : sans [`Outlet`] posé sur
//! l'application, rien ne sonne. [`Speakers`] est le seul à toucher la carte son.
mod synth;

use chrono::NaiveDate;
use gpui::{App, Global};
use memora::domain::{profile::ProfileId, review::ReviewId, sound::Volume};
use rodio::{DeviceSinkBuilder, buffer::SamplesBuffer};
use std::{
    collections::HashSet,
    num::{NonZeroU16, NonZeroU32},
    sync::mpsc::{SyncSender, sync_channel},
    thread,
    time::Duration,
};

/// Le catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    /// Un J validé.
    Validation,
    /// Plus aucun J à faire aujourd'hui.
    DayEnd,
}

/// Sortie des sons. `play` rend la main aussitôt et ne signale aucun échec : rien de ce
/// que fait l'élève n'en dépend.
pub trait Output {
    fn play(&self, sound: Sound, volume: Volume);
}

/// La sortie de l'application, absente des tests.
pub struct Outlet(pub Box<dyn Output>);

impl Global for Outlet {}

pub fn play(sound: Sound, volume: Volume, cx: &App) {
    if let Some(outlet) = cx.try_global::<Outlet>() {
        outlet.0.play(sound, volume);
    }
}

/// Clé d'un événement : reçu deux fois, il ne sonne qu'une.
#[derive(Debug, PartialEq, Eq, Hash)]
enum Event {
    Validated(ReviewId),
    DayDone(ProfileId, NaiveDate),
}

/// Événements déjà vus depuis le lancement, sons coupés compris : les activer ne fait pas
/// sonner le passé.
#[derive(Default)]
pub struct Chimes(HashSet<Event>);

impl Chimes {
    /// Son d'un J validé, `day_done` quand il ne reste rien à faire ce jour-là. Un seul
    /// son par événement : la fin de journée remplace la validation.
    pub fn validated(
        &mut self,
        review: ReviewId,
        day_done: Option<(ProfileId, NaiveDate)>,
    ) -> Option<Sound> {
        if !self.0.insert(Event::Validated(review)) {
            return None;
        }
        let ends = day_done.is_some_and(|(owner, date)| self.0.insert(Event::DayDone(owner, date)));
        Some(if ends {
            Sound::DayEnd
        } else {
            Sound::Validation
        })
    }
}

/// Sons en attente, au plus. Au-delà ils sont abandonnés : un son en retard ne dit plus
/// rien.
const WAITING: usize = 1;
/// Laissé à la carte son pour vider son tampon avant qu'elle soit fermée.
const TAIL: Duration = Duration::from_millis(150);

/// La carte son de l'ordinateur, sur un fil à part : l'ouvrir peut être lent ou échouer.
pub struct Speakers(SyncSender<(Sound, Volume)>);

impl Speakers {
    pub fn new() -> Self {
        Self::driven(sound_card)
    }

    /// `render` tourne sur le fil des sons, un son après l'autre.
    fn driven(mut render: impl FnMut(Sound, Volume) + Send + 'static) -> Self {
        let (queue, wanted) = sync_channel::<(Sound, Volume)>(WAITING);
        let worker = thread::Builder::new().name("memora-sons".into());
        // Sans fil, la file n'a pas de lecteur et les sons sont simplement perdus.
        let _ = worker.spawn(move || {
            for (sound, volume) in wanted {
                render(sound, volume);
            }
        });
        Self(queue)
    }
}

impl Output for Speakers {
    fn play(&self, sound: Sound, volume: Volume) {
        let _ = self.0.try_send((sound, volume));
    }
}

/// Ouvre la sortie par défaut le temps d'un son : le choix d'un casque branché entre
/// temps est suivi, et rien ne reste ouvert. Sans périphérique, silence.
fn sound_card(sound: Sound, volume: Volume) {
    // Pas `open_default_sink` : en échec, il joue sur un autre périphérique, par exemple
    // les haut-parleurs alors que l'élève écoute au casque.
    let opened = DeviceSinkBuilder::from_default_device()
        .and_then(|builder| builder.open_sink_or_fallback());
    let Ok(mut device) = opened else {
        return;
    };
    device.log_on_drop(false);
    let samples = synth::samples(sound, volume);
    let lasts = Duration::from_secs_f64(samples.len() as f64 / f64::from(synth::RATE));
    if let (Some(mono), Some(rate)) = (NonZeroU16::new(1), NonZeroU32::new(synth::RATE)) {
        device.mixer().add(SamplesBuffer::new(mono, rate, samples));
        thread::sleep(lasts + TAIL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn a_double_event_sounds_once() {
        let day: NaiveDate = "2026-12-23".parse().unwrap();
        let done = || Some((ProfileId::new("a"), day));
        let mut chimes = Chimes::default();
        let first = ReviewId::new("1");
        assert_eq!(
            chimes.validated(first.clone(), None),
            Some(Sound::Validation)
        );
        assert_eq!(chimes.validated(first.clone(), None), None);
        // Le même J redit, avec la journée finie entre-temps : toujours rien.
        assert_eq!(chimes.validated(first, done()), None);
        let last = ReviewId::new("2");
        assert_eq!(chimes.validated(last.clone(), done()), Some(Sound::DayEnd));
        assert_eq!(chimes.validated(last, done()), None);
        // La journée ne s'achève qu'une fois par jour et par profil.
        let more = chimes.validated(ReviewId::new("3"), done());
        assert_eq!(more, Some(Sound::Validation));
        let other = Some((ProfileId::new("b"), day));
        let theirs = chimes.validated(ReviewId::new("4"), other);
        assert_eq!(theirs, Some(Sound::DayEnd));
        let next = Some((ProfileId::new("a"), day.succ_opt().unwrap()));
        let tomorrow = chimes.validated(ReviewId::new("5"), next);
        assert_eq!(tomorrow, Some(Sound::DayEnd));
    }

    /// Une carte son qui ne répond plus ne retient pas l'appelant.
    #[test]
    fn a_stuck_device_never_holds_the_caller() {
        let (release, held) = mpsc::channel::<()>();
        let (started, starts) = mpsc::channel();
        let speakers = Speakers::driven(move |sound, _| {
            let _ = started.send(sound);
            let _ = held.recv();
        });
        speakers.play(Sound::Validation, Volume::default());
        assert_eq!(starts.recv().unwrap(), Sound::Validation);
        // Le fil des sons est bloqué : ces appels reviennent quand même.
        for _ in 0..100 {
            speakers.play(Sound::DayEnd, Volume::default());
        }
        drop(release);
        drop(speakers);
        // Un seul attendait, les autres sont abandonnés.
        assert_eq!(starts.iter().count(), WAITING);
    }
}
