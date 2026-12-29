//! One request: a live tinyasr session plus the rules that end it, or audio buffered for one pass at the end.
//!
//! The current tinyasr core ends sentences itself (its end-of-turn head, checked at 0.24 s and
//! again at 0.48 s into a pause, freezes the sentence as a `Commit`). This layer therefore does
//! not need the old branch's `pause_ends()` / `quiet_seconds()`: it tracks silence itself as the
//! time since the last *activity* — a loud chunk of audio or newly appeared words. (Word growth
//! alone overestimates silence: the last word appears before the speaker stops.) A `Commit` that
//! the core froze after its own VAD silence is a third signal, for loud backgrounds where the
//! energy estimate never sees quiet.
//!
//! Ending a Wyoming *request* needs stronger evidence than ending a sentence inside the core:
//! the core freezes at head score > 0.5, but a mid-sentence pause (“Set a timer for … ten
//! minutes”) scored 0.53–0.54 in testing, while genuine finishes scored 0.64–0.86. Requests
//! therefore end on the head only above [`HEAD_DONE_P`], else on the max-pause fallback.
//!
//! Context biasing (`set_context_phrases`) only affects beam search: with `beam == 1` (greedy)
//! the core ignores the context graph. Callers who set phrases should use `beam >= 2`.

use tinyasr::{Event, Models, Session, Word};

/// RMS below this counts as silence for the activity estimate.
const SILENCE_RMS: f32 = 0.008;
/// Head score above which a pause ends the request (see the module docs).
const HEAD_DONE_P: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndOfSpeech {
    Tinyasr,
    HomeAssistant,
}

/// `Whole`: buffer, one pass at the end (HA ends the request; slow CPUs). `Live`: stream, tinyasr may end it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Whole,
    Live,
}

#[derive(Clone, Debug)]
pub struct TurnConfig {
    pub mode: Mode,
    pub end_of_speech: EndOfSpeech,
    pub beam: usize,
    /// Trade CPU for latency/accuracy in live sessions (see tinyasr `Options::low_cpu`).
    pub low_cpu: bool,
    pub no_speech_seconds: f32,
    pub max_seconds: f32,
    /// tinyasr's "finished" counts only after this much silence (HA's own default end of speech).
    pub min_pause_seconds: f32,
    /// After speech, this much silence ends the request whatever tinyasr's end-of-turn head says.
    pub max_pause_seconds: f32,
    pub wake_words: Vec<String>,
    pub debug: bool,
    /// Explicit hotword phrases biasing full-context re-decodes (beam >= 2 only).
    pub context_phrases: Vec<String>,
    /// Household context text file (one phrase per line, `#` comments allowed).
    pub context_file: Option<String>,
    /// Per-token context bonus; 0 uses TinyASR's default (1.3).
    pub context_score: f32,
}

impl Default for TurnConfig {
    fn default() -> TurnConfig {
        TurnConfig {
            mode: Mode::Whole,
            end_of_speech: EndOfSpeech::Tinyasr,
            // The current core's greedy pass garbles short commands ("Return on the
            // kitchen light"); beam 4 is its own default and costs ~0.1 s here.
            beam: 4,
            low_cpu: false,
            no_speech_seconds: 8.0,
            max_seconds: 30.0,
            min_pause_seconds: 0.7,
            max_pause_seconds: 1.25,
            wake_words: [
                "alexa",
                "алекса",
                "echo",
                "эхо",
                "computer",
                "компьютер",
                "amazon",
                "амазон",
                "ziggy",
            ]
            .map(String::from)
            .to_vec(),
            debug: false,
            context_phrases: Vec::new(),
            context_file: None,
            context_score: 0.0,
        }
    }
}

/// Phrases the core's context graph will actually use: it takes at most the first 64.
pub const MAX_CONTEXT_PHRASES: usize = 64;

impl TurnConfig {
    /// Explicit phrases plus phrases read from `context_file`, de-duplicated (case-insensitive,
    /// first occurrence wins so file order is the priority order) and capped at
    /// [`MAX_CONTEXT_PHRASES`]. An unreadable file yields just the explicit phrases.
    pub fn effective_context_phrases(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        let push = |p: &str, out: &mut Vec<String>, seen: &mut Vec<String>| {
            let p = p.trim();
            if p.is_empty() || out.len() >= MAX_CONTEXT_PHRASES {
                return;
            }
            let key = p.to_lowercase();
            if seen.contains(&key) {
                return;
            }
            seen.push(key);
            out.push(p.to_string());
        };
        for p in &self.context_phrases {
            push(p, &mut out, &mut seen);
        }
        if let Some(path) = &self.context_file
            && let Ok(text) = std::fs::read_to_string(path)
        {
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                push(line, &mut out, &mut seen);
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    Pause,
    NoSpeech,
    MaxLength,
    AudioStop,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub text: String,
    pub reason: EndReason,
    pub audio_seconds: f32,
}

enum Engine<'m> {
    // Boxed: a Session is ~1 KB, the Whole variant is a Vec header.
    Live(Box<Session<'m>>),
    Whole { audio: Vec<f32> },
}

pub struct Turn<'m> {
    engine: Engine<'m>,
    models: &'m Models,
    lang: String,
    cfg: TurnConfig,
    context: Vec<String>,
    wake: Vec<String>,
    carry: Option<u8>,
    samples: u64,
    committed: Vec<Word>,
    last_partial: Vec<Word>,
    heard: bool,
    /// Most visible words (committed + partial) ever seen; growth means the speaker is talking.
    max_visible: usize,
    /// Sample count at the last growth of visible words.
    last_growth: u64,
    /// Sample count at the last activity (loud audio or visible-word growth).
    last_activity: u64,
    /// Sample count when the end-of-turn head last said "finished" for the current pause.
    head_done_at: Option<u64>,
}

/// The model's language for a requested code: the same code (case and `_`/`-` aside), else the first with the same
/// base (`"ru-RU"` → `"ru"`, `"uz"` → `"uz-Latn"`).
pub fn pick_lang(requested: &str, langs: &[&str]) -> Option<String> {
    let norm = |s: &str| s.trim().to_lowercase().replace('_', "-");
    let base = |s: &str| norm(s).split('-').next().unwrap_or("").to_string();
    let r = norm(requested);
    if r.is_empty() {
        return None;
    }
    let pick = langs
        .iter()
        .find(|l| norm(l) == r)
        .or_else(|| langs.iter().find(|l| base(l) == base(&r)));
    pick.map(|l| l.to_string())
}

pub fn join_words(words: &[Word]) -> String {
    let mut s = String::new();
    for w in words {
        if !s.is_empty() && !w.join {
            s.push(' ');
        }
        s.push_str(&w.text);
    }
    s
}

/// Lowercase, letters and digits only, single spaces.
fn normalize_text(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    s.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl<'m> Turn<'m> {
    pub fn new(models: &'m Models, lang: &str, cfg: &TurnConfig) -> Result<Turn<'m>, String> {
        let context = cfg.effective_context_phrases();
        let engine = match cfg.mode {
            Mode::Live => {
                let mut session = Session::new(
                    models,
                    lang,
                    tinyasr::Options {
                        beam: cfg.beam,
                        low_cpu: cfg.low_cpu,
                        ..Default::default()
                    },
                )?;
                if !context.is_empty() || cfg.context_score != 0.0 {
                    let refs: Vec<&str> = context.iter().map(|s| s.as_str()).collect();
                    session.set_context_phrases(&refs, cfg.context_score);
                }
                Engine::Live(Box::new(session))
            }
            Mode::Whole => Engine::Whole { audio: Vec::new() },
        };
        Ok(Turn {
            engine,
            models,
            lang: lang.to_string(),
            cfg: cfg.clone(),
            context,
            wake: cfg.wake_words.iter().map(|w| normalize_text(w)).collect(),
            carry: None,
            samples: 0,
            committed: Vec::new(),
            last_partial: Vec::new(),
            heard: false,
            max_visible: 0,
            last_growth: 0,
            last_activity: 0,
            head_done_at: None,
        })
    }

    fn audio_seconds(&self) -> f32 {
        self.samples as f32 / tinyasr::SAMPLE_RATE as f32
    }

    /// Words beyond a wake word alone.
    fn is_speech(&self, words: &[Word]) -> bool {
        let t = normalize_text(&join_words(words));
        !t.is_empty() && !self.wake.contains(&t)
    }

    /// Silence with no new words, in seconds.
    fn quiet_growth(&self) -> f32 {
        (self.samples - self.last_growth) as f32 / tinyasr::SAMPLE_RATE as f32
    }

    /// Silence with no activity (loud audio or new words), in seconds: the primary estimate.
    fn quiet_activity(&self) -> f32 {
        (self.samples - self.last_activity) as f32 / tinyasr::SAMPLE_RATE as f32
    }

    /// Fold one batch of session events in; true when speech words were committed/replaced.
    fn take(&mut self, events: Vec<Event>) -> bool {
        let mut committed_speech = false;
        for e in events {
            match e {
                Event::Commit(words) => {
                    self.committed.extend(words);
                    committed_speech |= self.is_speech(&self.committed);
                    self.heard |= committed_speech;
                }
                Event::Replace(words) => {
                    self.committed = words;
                    committed_speech |= self.is_speech(&self.committed);
                    self.heard |= committed_speech;
                }
                Event::Partial { open, tail } => {
                    self.last_partial = open.into_iter().chain(tail).collect();
                    let mut all = self.committed.clone();
                    all.extend(self.last_partial.iter().cloned());
                    self.heard |= self.is_speech(&all);
                }
                Event::Eou { at, p } => {
                    if self.cfg.debug {
                        eprintln!("end of turn head at {at:.2} s: {p:.2}");
                    }
                    if p > HEAD_DONE_P && self.head_done_at.is_none() {
                        let mut all = self.committed.clone();
                        all.extend(self.last_partial.iter().cloned());
                        if self.is_speech(&all) {
                            self.head_done_at = Some(self.samples);
                        }
                    }
                }
            }
        }
        // Growth of visible words means speech is ongoing: reset activity and the head verdict.
        let visible = self.committed.len() + self.last_partial.len();
        if visible > self.max_visible {
            self.max_visible = visible;
            self.last_growth = self.samples;
            self.last_activity = self.samples;
            if self.head_done_at.is_some_and(|at| at < self.samples) {
                self.head_done_at = None;
            }
        }
        committed_speech
    }

    fn conclude(&mut self, reason: EndReason) -> Outcome {
        let text = match &mut self.engine {
            Engine::Live(session) => {
                let events = session.finish();
                self.take(events);
                join_words(&self.committed)
            }
            Engine::Whole { audio } => whole_pass(
                self.models,
                audio,
                &self.lang,
                self.cfg.beam,
                &self.context,
                self.cfg.context_score,
            ),
        };
        // A punctuation-only "transcript" (the model on silence) is no transcript.
        let text = if normalize_text(&text).is_empty() {
            String::new()
        } else {
            text
        };
        Outcome {
            text,
            reason,
            audio_seconds: self.audio_seconds(),
        }
    }

    /// 16-bit little-endian PCM, any length (an odd last byte waits for the next call).
    pub fn push_bytes(&mut self, pcm: &[u8]) -> Option<Outcome> {
        let mut bytes = Vec::with_capacity(pcm.len() + 1);
        bytes.extend(self.carry.take());
        bytes.extend_from_slice(pcm);
        if bytes.len() % 2 == 1 {
            self.carry = bytes.pop();
        }
        let x: Vec<f32> = bytes
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect();
        self.samples += x.len() as u64;

        // Loud audio is activity, whatever the recognizer has (or has not) made of it yet.
        if !x.is_empty() {
            let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
            if rms >= SILENCE_RMS {
                self.last_activity = self.samples;
            }
        }

        let session = match &mut self.engine {
            Engine::Live(session) => session,
            Engine::Whole { audio } => {
                audio.extend_from_slice(&x);
                return (self.audio_seconds() >= self.cfg.max_seconds)
                    .then(|| self.conclude(EndReason::MaxLength));
            }
        };
        let events = session.push(&x);
        let committed_speech = self.take(events);

        if self.cfg.end_of_speech == EndOfSpeech::Tinyasr {
            let quiet = self.quiet_activity();
            let head_quiet = match self.head_done_at {
                // The head is first asked 0.24 s into a pause, so add that head start.
                Some(at) => {
                    quiet.max((self.samples - at) as f32 / tinyasr::SAMPLE_RATE as f32 + 0.24)
                }
                None => quiet,
            };
            if (self.head_done_at.is_some() && head_quiet >= self.cfg.min_pause_seconds)
                || (self.heard && quiet >= self.cfg.max_pause_seconds)
                // Loud background: energy never sees quiet, but the core froze a sentence
                // after its own VAD silence and no words have appeared since.
                || (self.heard && committed_speech && self.quiet_growth() >= self.cfg.max_pause_seconds)
            {
                return Some(self.conclude(EndReason::Pause));
            }
        }
        if !self.heard && self.audio_seconds() >= self.cfg.no_speech_seconds {
            return Some(Outcome {
                text: String::new(),
                reason: EndReason::NoSpeech,
                audio_seconds: self.audio_seconds(),
            });
        }
        if self.audio_seconds() >= self.cfg.max_seconds {
            return Some(self.conclude(EndReason::MaxLength));
        }
        None
    }

    pub fn finish(mut self) -> Outcome {
        self.conclude(EndReason::AudioStop)
    }
}

/// One full-context pass; a beam search that finds no words is retried greedy (it can miss a clear sentence).
fn whole_pass(
    models: &Models,
    audio: &[f32],
    lang: &str,
    beam: usize,
    context: &[String],
    context_score: f32,
) -> String {
    let run = |beam: usize| -> String {
        let Ok(mut t) = tinyasr::Transcription::new(models, lang, beam) else {
            return String::new();
        };
        if !context.is_empty() || context_score != 0.0 {
            let refs: Vec<&str> = context.iter().map(|s| s.as_str()).collect();
            t.set_context_phrases(&refs, context_score);
        }
        t.push(audio);
        t.finish();
        let words: Vec<Word> = t.by_ref().flatten().collect();
        join_words(&words)
    };
    let text = run(beam);
    if text.is_empty() && beam > 1 {
        run(1)
    } else {
        text
    }
}
