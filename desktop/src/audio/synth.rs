//! Les sons de Memora, calculés ici : aucun fichier audio, rien de téléchargé.
//!
//! Pour les écrire en fichiers WAV et les écouter hors de l'application :
//! `MEMORA_SONS=/un/dossier cargo test -p memora-desktop ecrire_les_sons -- --ignored`
use super::Sound;
use memora::domain::sound::Volume;
use std::f32::consts::TAU;

pub const RATE: u32 = 44_100;

/// Amplitude maximale au volume 100, la moitié de ce que la sortie permet.
const PEAK: f32 = 0.5;
/// Montée de chaque note, en secondes : sans elle, on entend un claquement.
const ATTACK: f32 = 0.008;
/// Fondu final, pour finir sur le silence.
const RELEASE: f32 = 0.03;

/// Une note : départ et durée en secondes, fréquence en hertz.
struct Note(f32, f32, f32);

/// Mi puis si, montant et bref.
const VALIDATION: &[Note] = &[Note(0., 0.18, 659.26), Note(0.08, 0.26, 987.77)];
/// Do, mi, sol, do : un accord égrené qui se pose.
const DAY_END: &[Note] = &[
    Note(0., 0.3, 523.25),
    Note(0.12, 0.3, 659.26),
    Note(0.24, 0.3, 783.99),
    Note(0.36, 0.7, 1046.5),
];

fn notes(sound: Sound) -> &'static [Note] {
    match sound {
        Sound::Validation => VALIDATION,
        Sound::DayEnd => DAY_END,
    }
}

/// Une voie, `RATE` valeurs par seconde, entre -1 et 1.
pub fn samples(sound: Sound, volume: Volume) -> Vec<f32> {
    let notes = notes(sound);
    let at = |seconds: f32| (seconds * RATE as f32) as usize;
    let length = notes.iter().map(|n| at(n.0 + n.1)).max().unwrap_or(0);
    let mut mix = vec![0_f32; length];
    for &Note(start, lasts, pitch) in notes {
        let tail = &mut mix[at(start)..];
        for (i, value) in tail.iter_mut().take(at(lasts)).enumerate() {
            let t = i as f32 / RATE as f32;
            let envelope = (t / ATTACK).min(1.)
                * ((lasts - t) / RELEASE).clamp(0., 1.)
                * (-4. * t / lasts).exp();
            let wave = (TAU * pitch * t).sin() + 0.25 * (TAU * 2. * pitch * t).sin();
            *value += wave * envelope;
        }
    }
    let loudest = mix.iter().fold(0_f32, |max, v| max.max(v.abs()));
    let gain = PEAK * f32::from(volume.percent()) / 100. / loudest.max(f32::EPSILON);
    mix.iter_mut().for_each(|value| *value *= gain);
    mix
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [(Sound, &str); 2] = [
        (Sound::Validation, "validation"),
        (Sound::DayEnd, "journee"),
    ];

    #[test]
    fn sounds_are_short_quiet_and_end_on_silence() {
        for (sound, name) in ALL {
            let full = samples(sound, Volume::STEPS[4]);
            let seconds = full.len() as f32 / RATE as f32;
            assert!((0.2..1.2).contains(&seconds), "{name} : {seconds}");
            let peak = |samples: &[f32]| samples.iter().fold(0_f32, |m, v| m.max(v.abs()));
            assert!((peak(&full) - PEAK).abs() < 1e-3, "{name}");
            assert!((peak(&samples(sound, Volume::STEPS[0])) - PEAK / 5.).abs() < 1e-3);
            assert_eq!(full[0], 0., "{name}");
            assert!(full.last().unwrap().abs() < 0.01, "{name}");
        }
    }

    /// WAV d'une voie en 16 bits.
    fn wav(samples: &[f32]) -> Vec<u8> {
        let data = samples.len() as u32 * 2;
        let mut file = Vec::new();
        file.extend(b"RIFF");
        file.extend((36 + data).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16_u32.to_le_bytes());
        file.extend(1_u16.to_le_bytes());
        file.extend(1_u16.to_le_bytes());
        file.extend(RATE.to_le_bytes());
        file.extend((RATE * 2).to_le_bytes());
        file.extend(2_u16.to_le_bytes());
        file.extend(16_u16.to_le_bytes());
        file.extend(b"data");
        file.extend(data.to_le_bytes());
        for value in samples {
            file.extend(((value * f32::from(i16::MAX)) as i16).to_le_bytes());
        }
        file
    }

    #[test]
    #[ignore = "écrit les sons en fichiers, à la demande"]
    fn ecrire_les_sons() {
        let folder = std::env::var_os("MEMORA_SONS").expect("MEMORA_SONS : dossier de sortie");
        let folder = std::path::PathBuf::from(folder);
        std::fs::create_dir_all(&folder).unwrap();
        for (sound, name) in ALL {
            let file = folder.join(format!("{name}.wav"));
            std::fs::write(file, wav(&samples(sound, Volume::default()))).unwrap();
        }
    }
}
