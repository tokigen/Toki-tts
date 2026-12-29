use std::path::PathBuf;

use tinyasr_wyoming::config::Config;
use tinyasr_wyoming::turn::{EndOfSpeech, Mode, TurnConfig};

fn parse(args: &[&str]) -> Result<Config, String> {
    Config::from_args(args.iter().map(|s| s.to_string()))
}

#[test]
fn defaults() {
    let c = parse(&[]).unwrap();
    assert_eq!(c.listen, "0.0.0.0:10300");
    assert_eq!(c.asr_file, PathBuf::from("/models/en-ru-uk.tzf"));
    assert_eq!(c.vad_file, PathBuf::from("/models/silero_vad.onnx"));
    assert_eq!(c.threads, 0);
    assert_eq!(c.turn.beam, 4);
    assert_eq!(c.turn.mode, Mode::Whole);
    assert_eq!(c.turn.end_of_speech, EndOfSpeech::Tinyasr);
    assert_eq!(c.turn.no_speech_seconds, 8.0);
    assert_eq!(c.turn.max_seconds, 30.0);
    assert_eq!(c.turn.min_pause_seconds, 0.7);
    assert_eq!(c.turn.max_pause_seconds, 1.25);
    assert!(!c.turn.debug);
    assert!(c.turn.wake_words.contains(&"alexa".to_string()));
    assert!(c.turn.wake_words.contains(&"алекса".to_string()));
}

#[test]
fn parses_flags() {
    let c = parse(&[
        "--listen",
        "127.0.0.1:1",
        "--models",
        "/m",
        "--beam",
        "1",
        "--threads",
        "4",
        "--end-of-speech",
        "home_assistant",
        "--no-speech-seconds",
        "5",
        "--max-seconds",
        "20",
        "--min-pause-seconds",
        "0.5",
        "--max-pause-seconds",
        "2",
        "--wake-words",
        "alexa,echo",
        "--debug",
        "--mode",
        "live",
    ])
    .unwrap();
    assert_eq!(c.listen, "127.0.0.1:1");
    assert_eq!(c.asr_file, PathBuf::from("/m/en-ru-uk.tzf"));
    assert_eq!((c.turn.beam, c.threads), (1, 4));
    assert_eq!(c.turn.end_of_speech, EndOfSpeech::HomeAssistant);
    assert_eq!((c.turn.no_speech_seconds, c.turn.max_seconds), (5.0, 20.0));
    assert_eq!(
        (c.turn.min_pause_seconds, c.turn.max_pause_seconds),
        (0.5, 2.0)
    );
    assert_eq!(c.turn.wake_words, vec!["alexa", "echo"]);
    assert!(c.turn.debug);
    assert_eq!(c.turn.mode, Mode::Live);
}

#[test]
fn bad_value_names_flag() {
    let e = parse(&["--beam", "x"]).unwrap_err();
    assert!(e.contains("--beam"), "{e}");
    let e = parse(&["--end-of-speech", "maybe"]).unwrap_err();
    assert!(e.contains("--end-of-speech"), "{e}");
    let e = parse(&["--mode", "x"]).unwrap_err();
    assert!(e.contains("--mode"), "{e}");
}

#[test]
fn unknown_flag_named() {
    let e = parse(&["--nope"]).unwrap_err();
    assert!(e.contains("--nope"), "{e}");
}

#[test]
fn missing_value_named() {
    let e = parse(&["--threads"]).unwrap_err();
    assert!(e.contains("--threads"), "{e}");
}

#[test]
fn effective_threads_auto() {
    let auto = parse(&[]).unwrap().effective_threads();
    assert!((1..=8).contains(&auto), "{auto}");
    assert_eq!(parse(&["--threads", "3"]).unwrap().effective_threads(), 3);
}

#[test]
fn parses_context_and_low_cpu_flags() {
    let c = parse(&[
        "--context-phrases",
        "kitchen light;Jen and Mike",
        "--context-score",
        "1.8",
        "--low-cpu",
        "--beam",
        "1",
    ])
    .unwrap();
    assert_eq!(
        c.turn.context_phrases,
        vec!["kitchen light", "Jen and Mike"]
    );
    assert_eq!(c.turn.context_score, 1.8);
    assert!(c.turn.low_cpu);
    assert!(!c.warnings().is_empty()); // beam 1 with phrases must warn
    assert!(c.warnings().iter().any(|w| w.contains("beam")));
}

#[test]
fn context_score_range_checked() {
    let e = parse(&["--context-score", "9"]).unwrap_err();
    assert!(e.contains("--context-score"), "{e}");
    let e = parse(&["--context-score", "-1"]).unwrap_err();
    assert!(e.contains("--context-score"), "{e}");
}

#[test]
fn pause_bounds_checked() {
    let e = parse(&["--min-pause-seconds", "2", "--max-pause-seconds", "1"]).unwrap_err();
    assert!(e.contains("max-pause"), "{e}");
    let e = parse(&["--max-seconds", "0"]).unwrap_err();
    assert!(e.contains("--max-seconds"), "{e}");
    let e = parse(&["--no-speech-seconds", "5", "--max-seconds", "5"]).unwrap_err();
    assert!(e.contains("greater"), "{e}");
}

#[test]
fn effective_context_phrases_dedupes_and_caps() {
    let dir = std::env::temp_dir().join(format!("tinyasr-wyoming-ctx-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("hotwords.txt");
    std::fs::write(
        &file,
        "# comment\nLiving Room\n\nliving room\nMike's Lamp\n",
    )
    .unwrap();
    let cfg = TurnConfig {
        context_phrases: vec!["kitchen light".into()],
        context_file: Some(file.to_string_lossy().into_owned()),
        ..TurnConfig::default()
    };
    assert_eq!(
        cfg.effective_context_phrases(),
        vec!["kitchen light", "Living Room", "Mike's Lamp"]
    );
    let many: Vec<String> = (0..200).map(|i| format!("phrase {i}")).collect();
    let cfg = TurnConfig {
        context_phrases: many,
        ..TurnConfig::default()
    };
    assert_eq!(cfg.effective_context_phrases().len(), 64);
}

#[test]
fn missing_context_file_warns() {
    let c = parse(&["--context-file", "/nonexistent/hotwords.txt"]).unwrap();
    assert!(
        c.warnings().iter().any(|w| w.contains("context-file")),
        "{:?}",
        c.warnings()
    );
}

#[test]
fn asr_and_vad_files() {
    let c = parse(&["--asr", "/data/uz.tzf", "--vad", "/v/silero.onnx"]).unwrap();
    assert_eq!(c.asr_file, PathBuf::from("/data/uz.tzf"));
    assert_eq!(c.vad_file, PathBuf::from("/v/silero.onnx"));
    let c = parse(&["--asr", "/data/uz.tzf", "--models", "/m"]).unwrap();
    assert_eq!(c.asr_file, PathBuf::from("/data/uz.tzf"));
    assert_eq!(c.vad_file, PathBuf::from("/m/silero_vad.onnx"));
}
