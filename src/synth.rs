//! A tiny chiptune synthesizer. Every sound and both music loops are
//! generated at start-up, so the game ships no audio files.

use crate::game::Sfx;

pub const RATE: u32 = 22_050;

#[derive(Clone, Copy)]
enum Wave {
    Square(f32),
    Triangle,
    Saw,
    Noise,
}

/// A tiny deterministic noise source.
struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    }
}

fn osc(wave: Wave, phase: f32, noise: &mut Lcg) -> f32 {
    let p = phase.fract();
    match wave {
        Wave::Square(duty) => {
            if p < duty {
                1.0
            } else {
                -1.0
            }
        }
        Wave::Triangle => 1.0 - 4.0 * (p - 0.5).abs(),
        Wave::Saw => 2.0 * p - 1.0,
        Wave::Noise => noise.next(),
    }
}

/// A sweep from `f0` to `f1` Hz with a short attack and linear decay.
fn tone(out: &mut Vec<f32>, start: f32, dur: f32, f0: f32, f1: f32, wave: Wave, vol: f32) {
    let n = (dur * RATE as f32) as usize;
    let at = (start * RATE as f32) as usize;
    if out.len() < at + n {
        out.resize(at + n, 0.0);
    }
    let mut phase = 0.0;
    let mut noise = Lcg(0x1234_5678 ^ (f0 as u32));
    let attack = (0.004 * RATE as f32) as usize;
    for i in 0..n {
        let t = i as f32 / n as f32;
        let f = f0 + (f1 - f0) * t;
        phase += f / RATE as f32;
        let env = if i < attack {
            i as f32 / attack as f32
        } else {
            1.0 - t
        };
        out[at + i] += osc(wave, phase, &mut noise) * env * vol;
    }
}

pub fn sfx(s: Sfx) -> Vec<f32> {
    use Wave::*;
    let mut o = Vec::new();
    match s {
        Sfx::Swing => tone(&mut o, 0.0, 0.12, 900.0, 300.0, Noise, 0.25),
        Sfx::Hit => {
            tone(&mut o, 0.0, 0.08, 220.0, 110.0, Square(0.5), 0.3);
            tone(&mut o, 0.0, 0.06, 2000.0, 800.0, Noise, 0.15);
        }
        Sfx::EnemyDie => {
            tone(&mut o, 0.0, 0.25, 600.0, 80.0, Square(0.25), 0.25);
            tone(&mut o, 0.0, 0.3, 1500.0, 200.0, Noise, 0.15);
        }
        Sfx::Hurt => {
            tone(&mut o, 0.0, 0.1, 300.0, 250.0, Square(0.5), 0.3);
            tone(&mut o, 0.1, 0.15, 200.0, 120.0, Square(0.5), 0.3);
        }
        Sfx::Gem => {
            tone(&mut o, 0.0, 0.06, 1318.5, 1318.5, Square(0.25), 0.2);
            tone(&mut o, 0.06, 0.12, 1975.5, 1975.5, Square(0.25), 0.2);
        }
        Sfx::Heart => {
            for (i, f) in [523.3, 659.3, 784.0, 1046.5].iter().enumerate() {
                tone(&mut o, i as f32 * 0.05, 0.08, *f, *f, Triangle, 0.35);
            }
        }
        Sfx::Cut => tone(&mut o, 0.0, 0.15, 3000.0, 1200.0, Noise, 0.2),
        Sfx::Door => {
            tone(&mut o, 0.0, 0.3, 90.0, 50.0, Square(0.5), 0.3);
            tone(&mut o, 0.0, 0.3, 400.0, 100.0, Noise, 0.2);
        }
        Sfx::Chest => {
            tone(&mut o, 0.0, 0.08, 392.0, 392.0, Square(0.5), 0.2);
            tone(&mut o, 0.08, 0.08, 523.3, 523.3, Square(0.5), 0.2);
        }
        Sfx::Item => {
            for (i, f) in [523.3, 659.3, 784.0, 1046.5, 784.0, 1046.5]
                .iter()
                .enumerate()
            {
                let d = if i == 5 { 0.35 } else { 0.09 };
                tone(&mut o, i as f32 * 0.09, d, *f, *f, Square(0.5), 0.18);
            }
        }
        Sfx::Text => tone(&mut o, 0.0, 0.025, 880.0, 880.0, Square(0.5), 0.08),
        Sfx::BossRoar => {
            tone(&mut o, 0.0, 0.7, 120.0, 60.0, Saw, 0.3);
            tone(&mut o, 0.0, 0.7, 500.0, 150.0, Noise, 0.2);
        }
        Sfx::Thorn => tone(&mut o, 0.0, 0.2, 1200.0, 400.0, Square(0.125), 0.15),
        Sfx::Victory => {
            let notes = [523.3, 523.3, 523.3, 698.5, 880.0, 784.0, 1046.5];
            let lens = [0.1, 0.1, 0.1, 0.3, 0.3, 0.2, 0.7];
            let mut t = 0.0;
            for (f, d) in notes.iter().zip(lens) {
                tone(&mut o, t, d, *f, *f, Square(0.5), 0.2);
                tone(&mut o, t, d, *f / 2.0, *f / 2.0, Triangle, 0.25);
                t += d;
            }
        }
        Sfx::Stairs => {
            for i in 0..6 {
                let f = 600.0 - i as f32 * 70.0;
                tone(&mut o, i as f32 * 0.06, 0.06, f, f, Square(0.5), 0.15);
            }
        }
        Sfx::Locked => {
            tone(&mut o, 0.0, 0.06, 1800.0, 1600.0, Square(0.5), 0.15);
            tone(&mut o, 0.0, 0.1, 4000.0, 2000.0, Noise, 0.12);
        }
    }
    o
}

fn midi(n: u8) -> f32 {
    440.0 * 2f32.powf((n as f32 - 69.0) / 12.0)
}

/// Renders a looping track from eighth-note steps. `0` is a rest; a note
/// holds until the next note or rest.
fn track(bpm: f32, melody: &[u8], bass: &[u8], lead: Wave) -> Vec<f32> {
    let step = 60.0 / bpm / 2.0;
    let len = melody.len().max(bass.len());
    let total = (step * len as f32 * RATE as f32) as usize;
    let mut out = vec![0.0; total];
    let voice = |notes: &[u8], wave: Wave, vol: f32, out: &mut Vec<f32>| {
        let mut i = 0;
        while i < notes.len() {
            let n = notes[i];
            let mut j = i + 1;
            while j < notes.len() && notes[j] == 0 && j - i < 4 {
                j += 1;
            }
            if n != 0 {
                let f = midi(n);
                let dur = step * (j - i) as f32 * 0.92;
                tone(out, step * i as f32, dur, f, f, wave, vol);
            }
            i = j;
        }
    };
    voice(melody, lead, 0.13, &mut out);
    voice(bass, Wave::Triangle, 0.22, &mut out);
    // Hi-hat ticks on the off-beats for drive.
    for k in 0..len {
        if k % 2 == 1 {
            tone(
                &mut out,
                step * k as f32,
                0.03,
                8000.0,
                6000.0,
                Wave::Noise,
                0.04,
            );
        }
    }
    out.truncate(total);
    out
}

pub fn overworld_music() -> Vec<f32> {
    #[rustfmt::skip]
    let melody = [
        72, 0, 76, 79, 77, 76, 74, 0,
        72, 74, 76, 0, 74, 72, 71, 0,
        69, 0, 72, 76, 74, 72, 71, 72,
        74, 0, 0, 0, 67, 0, 0, 0,
        72, 0, 76, 79, 81, 79, 77, 76,
        77, 0, 74, 77, 76, 74, 72, 0,
        71, 72, 74, 76, 77, 76, 74, 71,
        72, 0, 0, 0, 0, 0, 0, 0,
    ];
    let roots = [48, 43, 45, 43, 48, 41, 43, 48];
    let bass: Vec<u8> = roots
        .iter()
        .flat_map(|&r| [r, 0, r + 7, 0, r + 12, 0, r + 7, 0])
        .collect();
    track(132.0, &melody, &bass, Wave::Square(0.25))
}

pub fn dungeon_music() -> Vec<f32> {
    #[rustfmt::skip]
    let melody = [
        69, 0, 72, 0, 71, 0, 67, 0,
        69, 0, 0, 0, 64, 0, 0, 0,
        65, 0, 69, 0, 68, 0, 64, 0,
        69, 0, 0, 0, 0, 0, 0, 0,
        76, 0, 74, 0, 72, 0, 71, 0,
        72, 0, 69, 0, 0, 0, 0, 0,
        65, 0, 64, 0, 62, 0, 68, 0,
        69, 0, 0, 0, 0, 0, 0, 0,
    ];
    let roots = [45, 40, 41, 45, 48, 45, 38, 40];
    let bass: Vec<u8> = roots
        .iter()
        .flat_map(|&r| [r, 0, r, 0, r + 12, 0, r, 0])
        .collect();
    track(96.0, &melody, &bass, Wave::Square(0.5))
}

/// Encodes mono samples as a 16-bit PCM WAV file.
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        b.extend_from_slice(&v.to_le_bytes());
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_is_valid() {
        let w = wav(&[0.0, 0.5, -0.5]);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..12], b"WAVE");
        assert_eq!(w.len(), 44 + 6);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 6);
    }

    #[test]
    fn every_sound_is_audible_and_bounded() {
        use Sfx::*;
        for s in [
            Swing, Hit, EnemyDie, Hurt, Gem, Heart, Cut, Door, Chest, Item, Text, BossRoar, Thorn,
            Victory, Stairs, Locked,
        ] {
            let samples = sfx(s);
            assert!(!samples.is_empty(), "{s:?} is empty");
            let peak = samples.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.01 && peak <= 1.0, "{s:?} peak {peak}");
        }
    }

    #[test]
    fn music_loops_have_expected_length() {
        let o = overworld_music();
        let secs = o.len() as f32 / RATE as f32;
        assert!((secs - 64.0 * 60.0 / 132.0 / 2.0).abs() < 0.01);
        assert!(o.iter().all(|v| v.abs() <= 1.0));
        assert!(!dungeon_music().is_empty());
    }
}
