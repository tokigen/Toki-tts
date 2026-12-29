//! Command-line settings (the add-on's run.sh maps its options to these flags).

use std::path::PathBuf;
use std::str::FromStr;

use crate::turn::{EndOfSpeech, MAX_CONTEXT_PHRASES, Mode, TurnConfig};

#[derive(Clone, Debug)]
pub struct Config {
    pub listen: String,
    pub asr_file: PathBuf,
    pub vad_file: PathBuf,
    pub threads: usize,
    pub turn: TurnConfig,
}

fn num<T: FromStr>(flag: &str, v: &str) -> Result<T, String> {
    v.parse().map_err(|_| format!("{flag}: bad value {v:?}"))
}

impl Config {
    /// Arguments without the program name.
    pub fn from_args(args: impl Iterator<Item = String>) -> Result<Config, String> {
        let mut c = Config {
            listen: "0.0.0.0:10300".into(),
            asr_file: PathBuf::new(),
            vad_file: PathBuf::new(),
            threads: 0,
            turn: TurnConfig::default(),
        };
        let mut args = args;
        let (mut models_dir, mut asr, mut vad) = (PathBuf::from("/models"), None, None);
        while let Some(flag) = args.next() {
            if flag == "--debug" {
                c.turn.debug = true;
                continue;
            }
            if flag == "--low-cpu" {
                c.turn.low_cpu = true;
                continue;
            }
            let known = [
                "--listen",
                "--mode",
                "--models",
                "--asr",
                "--vad",
                "--beam",
                "--threads",
                "--end-of-speech",
                "--no-speech-seconds",
                "--max-seconds",
                "--min-pause-seconds",
                "--max-pause-seconds",
                "--wake-words",
                "--context-phrases",
                "--context-file",
                "--context-score",
            ];
            if !known.contains(&flag.as_str()) {
                return Err(format!("unknown flag {flag}"));
            }
            let v = args
                .next()
                .ok_or_else(|| format!("{flag}: missing value"))?;
            let f = flag.as_str();
            match f {
                "--listen" => c.listen = v,
                "--models" => models_dir = PathBuf::from(v),
                "--asr" => asr = Some(PathBuf::from(v)),
                "--vad" => vad = Some(PathBuf::from(v)),
                "--mode" => {
                    c.turn.mode = match v.as_str() {
                        "whole" => Mode::Whole,
                        "live" => Mode::Live,
                        _ => return Err(format!("{f}: bad value {v:?} (whole or live)")),
                    }
                }
                "--beam" => c.turn.beam = num(f, &v)?,
                "--threads" => c.threads = num(f, &v)?,
                "--end-of-speech" => {
                    c.turn.end_of_speech = match v.as_str() {
                        "tinyasr" => EndOfSpeech::Tinyasr,
                        "home_assistant" => EndOfSpeech::HomeAssistant,
                        _ => {
                            return Err(format!(
                                "{f}: bad value {v:?} (tinyasr or home_assistant)"
                            ));
                        }
                    }
                }
                "--no-speech-seconds" => c.turn.no_speech_seconds = num(f, &v)?,
                "--max-seconds" => c.turn.max_seconds = num(f, &v)?,
                "--min-pause-seconds" => c.turn.min_pause_seconds = num(f, &v)?,
                "--max-pause-seconds" => c.turn.max_pause_seconds = num(f, &v)?,
                "--wake-words" => {
                    c.turn.wake_words = v
                        .split(',')
                        .map(|w| w.trim().to_string())
                        .filter(|w| !w.is_empty())
                        .collect()
                }
                "--context-phrases" => {
                    c.turn.context_phrases = v
                        .split(';')
                        .map(|w| w.trim().to_string())
                        .filter(|w| !w.is_empty())
                        .collect()
                }
                "--context-file" => c.turn.context_file = Some(v),
                "--context-score" => c.turn.context_score = num(f, &v)?,
                _ => unreachable!(),
            }
        }
        c.asr_file = asr.unwrap_or_else(|| models_dir.join("en-ru-uk.tzf"));
        c.vad_file = vad.unwrap_or_else(|| models_dir.join("silero_vad.onnx"));
        if c.turn.beam == 0 || c.turn.beam > 16 {
            return Err(format!(
                "--beam: must be between 1 and 16, got {}",
                c.turn.beam
            ));
        }
        for (flag, v) in [
            ("--no-speech-seconds", c.turn.no_speech_seconds),
            ("--max-seconds", c.turn.max_seconds),
            ("--min-pause-seconds", c.turn.min_pause_seconds),
            ("--max-pause-seconds", c.turn.max_pause_seconds),
        ] {
            if !v.is_finite() || v <= 0.0 {
                return Err(format!("{flag}: must be a positive number, got {v}"));
            }
        }
        if c.turn.max_pause_seconds < c.turn.min_pause_seconds {
            return Err(format!(
                "--max-pause-seconds ({}) must not be below --min-pause-seconds ({})",
                c.turn.max_pause_seconds, c.turn.min_pause_seconds
            ));
        }
        if c.turn.max_seconds <= c.turn.no_speech_seconds {
            return Err("--max-seconds must be greater than --no-speech-seconds".into());
        }
        let s = c.turn.context_score;
        if !s.is_finite() || !(0.0..=5.0).contains(&s) {
            return Err(format!("--context-score: must be between 0 and 5, got {s}"));
        }
        if c.turn.context_phrases.len() > MAX_CONTEXT_PHRASES {
            return Err(format!(
                "--context-phrases: at most {MAX_CONTEXT_PHRASES} phrases are used, got {}",
                c.turn.context_phrases.len()
            ));
        }
        Ok(c)
    }

    /// Non-fatal problems worth a startup log line (context biasing needs beam >= 2, a
    /// context file that cannot be read silently drops all file phrases, ...).
    pub fn warnings(&self) -> Vec<String> {
        let mut w = Vec::new();
        let phrases = self.turn.effective_context_phrases();
        if !phrases.is_empty() && self.turn.beam == 1 {
            w.push(format!(
                "{} context phrase(s) configured but --beam is 1: context biasing only applies to beam search; raise --beam to at least 2",
                phrases.len()
            ));
        }
        if let Some(path) = &self.turn.context_file
            && std::fs::read_to_string(path).is_err()
        {
            w.push(format!(
                "--context-file {path}: cannot be read; its phrases will be ignored"
            ));
        }
        w
    }

    /// `threads`, or with 0 the machine's cores (at most 8).
    pub fn effective_threads(&self) -> usize {
        match self.threads {
            0 => std::thread::available_parallelism()
                .map_or(1, |n| n.get())
                .min(8),
            n => n,
        }
    }
}
