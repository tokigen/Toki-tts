use std::net::TcpListener;
use std::process::exit;
use std::time::Instant;

use tinyasr_wyoming::config::Config;
use tinyasr_wyoming::server::{load_models, serve};

fn main() {
    let cfg = match Config::from_args(std::env::args().skip(1)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("tinyasr-wyoming: {e}");
            exit(2);
        }
    };
    for warning in cfg.warnings() {
        eprintln!("tinyasr-wyoming: warning: {warning}");
    }
    let t0 = Instant::now();
    let models = match load_models(&cfg.asr_file, &cfg.vad_file, cfg.effective_threads()) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("tinyasr-wyoming: cannot load the models: {e}");
            exit(1);
        }
    };
    let models: &'static tinyasr::Models = Box::leak(Box::new(models));
    let cfg: &'static Config = Box::leak(Box::new(cfg));
    let listener = match TcpListener::bind(&cfg.listen) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("tinyasr-wyoming: cannot listen on {}: {e}", cfg.listen);
            exit(1);
        }
    };
    eprintln!(
        "tinyasr-wyoming {} listening on {}: model {}, languages {}, models loaded in {} ms, mode {:?}, {} threads, beam {}, end of speech {:?}",
        env!("CARGO_PKG_VERSION"),
        cfg.listen,
        cfg.asr_file.display(),
        models.langs().join(", "),
        t0.elapsed().as_millis(),
        cfg.turn.mode,
        cfg.effective_threads(),
        cfg.turn.beam,
        cfg.turn.end_of_speech,
    );
    let context = cfg.turn.effective_context_phrases();
    if !context.is_empty() {
        let shown: Vec<&str> = context.iter().take(8).map(|s| s.as_str()).collect();
        let tail = if context.len() > 8 {
            format!(", +{} more", context.len() - 8)
        } else {
            String::new()
        };
        eprintln!(
            "tinyasr-wyoming: {} context phrase(s) biasing (score {}, beam {}): {}{}",
            context.len(),
            if cfg.turn.context_score > 0.0 {
                cfg.turn.context_score.to_string()
            } else {
                "default".into()
            },
            cfg.turn.beam,
            shown.join(", "),
            tail,
        );
    }
    serve(listener, models, cfg);
}
