//! Piper for real: downloads Piper and one voice into a throwaway data folder, checks them, writes a sentence to a
//! WAV file (nothing is played). Not run by default (about 90 MB):
//!
//! `STILLSUIT_DATA_DIR=<empty folder> cargo test -p stillsuit-core --test live piper:: -- --ignored --nocapture`

use stillsuit_core::piper;

#[tokio::test]
#[ignore]
async fn download_and_speak_to_a_file() {
    let data =
        std::env::var("STILLSUIT_DATA_DIR").expect("set STILLSUIT_DATA_DIR to an empty folder");
    assert!(!data.is_empty());
    let mut last = 0;
    if !piper::installed() {
        piper::install(&mut |done, total| {
            let pct = done * 100 / total;
            if pct >= last + 25 {
                println!("  piper {pct} %");
                last = pct;
            }
        })
        .await
        .unwrap();
    }
    assert!(piper::installed());
    piper::install_voice("en_US-joe-medium", &mut |_, _| {})
        .await
        .unwrap();
    assert!(piper::voice_installed("en_US-joe-medium"));
    let wav = piper::dir().join("test.wav");
    let v = piper::pick_voice(Some("en_US-joe-medium")).unwrap();
    let t = std::time::Instant::now();
    piper::synthesize(v, None, "Attack in W7N7 by Invader.", &wav).unwrap();
    let size = std::fs::metadata(&wav).unwrap().len();
    println!(
        "  wav {size} bytes in {:?}; status {:?}",
        t.elapsed(),
        piper::status().used
    );
    assert!(size > 20_000, "a second of speech or more");
}
