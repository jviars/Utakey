//! Offline synthesis check: render a few notes through the same pipeline the
//! audio thread uses, and confirm real sound comes out.

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::audio::{build_events, Manner};
    use crate::midi::{read_midi, MidiOptions};

    #[test]
    fn canon_events_are_ordered_and_plausible() {
        let data = include_bytes!("../assets/canon-mids/canon_per_3_violini_e_basso.mid");
        let score = read_midi(data, &MidiOptions::default()).unwrap();
        let events = build_events(&score, 48000, (true, true), &Manner::WRITTEN);
        assert!(events.len() >= score.notes.len() * 2 - 2);
        for w in events.windows(2) {
            assert!(w[0].frame <= w[1].frame, "events out of order");
        }
        // first note is at t=0
        assert_eq!(events[0].frame, 0);
    }

    #[test]
    fn synthesis_produces_sound() {
        let sf_bytes: &[u8] = include_bytes!("../assets/upright-piano.sf2");
        let mut cursor = std::io::Cursor::new(sf_bytes);
        let sf = Arc::new(rustysynth::SoundFont::new(&mut cursor).unwrap());
        let settings = rustysynth::SynthesizerSettings::new(44100);
        let mut synth = rustysynth::Synthesizer::new(&sf, &settings).unwrap();
        synth.note_on(0, 60, 100);
        let mut left = vec![0f32; 4410];
        let mut right = vec![0f32; 4410];
        synth.render(&mut left, &mut right);
        let peak = left.iter().map(|x| x.abs()).fold(0f32, f32::max);
        assert!(peak > 0.01, "piano made no sound (peak {peak})");
        // and it should decay after note off
        synth.note_off(0, 60);
        let mut l2 = vec![0f32; 44100];
        let mut r2 = vec![0f32; 44100];
        synth.render(&mut l2, &mut r2);
        let late_peak = l2.iter().map(|x| x.abs()).fold(0f32, f32::max);
        assert!(late_peak < peak, "note did not decay: {late_peak} vs {peak}");
    }
}
