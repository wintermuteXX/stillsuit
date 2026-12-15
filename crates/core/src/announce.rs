//! Ties the event stream, the rules and the speaker together.

use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::mpsc;

use crate::{
    events::Event,
    rules::{local_minute, Engine, Utterance},
    voice::Speaker,
};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "notice", rename_all = "lowercase")]
pub enum Notice {
    /// Every event from the monitor, for display.
    Event { event: Event, matched: usize },
    /// A rule fired: spoken, or suppressed with a reason.
    Utterance { utterance: Utterance },
}

/// Runs until the event channel closes.
pub async fn run(mut events: mpsc::Receiver<Event>, mut engine: Engine, speaker: Speaker, mut on: impl FnMut(Notice)) {
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            ev = events.recv() => {
                let Some(ev) = ev else { return };
                let matched = engine.feed(&ev, Instant::now());
                on(Notice::Event { event: ev, matched });
                flush(&mut engine, &speaker, &mut on);
            }
            _ = tick.tick() => flush(&mut engine, &speaker, &mut on),
        }
    }
}

fn flush(engine: &mut Engine, speaker: &Speaker, on: &mut impl FnMut(Notice)) {
    for mut u in engine.due(Instant::now(), local_minute()) {
        if u.suppressed.is_none() && !speaker.say(u.priority, &u.text) {
            u.suppressed = Some(if speaker.muted() { "muted".into() } else { "queue full".into() });
        }
        on(Notice::Utterance { utterance: u });
    }
}
