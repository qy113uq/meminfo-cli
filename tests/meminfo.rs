use std::env;
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use meminfo::{
    classify, evaluate, parse_args, render_json, validate_thresholds, Command, Config, Level,
    MemInfo,
};

static NEXT: AtomicU32 = AtomicU32::new(0);

fn fixture(contents: &str) -> PathBuf {
    let id = NEXT.fetch_add(1, Ordering::SeqCst);
    let path = env::temp_dir().join(format!("meminfo-test-{}-{id}.txt", std::process::id()));
    fs::write(&path, contents).unwrap();
    path
}

#[test]
fn parses_available_and_swap_fields() {
    let text = "MemTotal: 1000 kB\nMemAvailable: 250 kB\nSwapTotal: 200 kB\nSwapFree: 150 kB\n";
    let mem = MemInfo::from_reader(Cursor::new(text)).unwrap();
    assert_eq!(mem.total_kb, 1000);
    assert_eq!(mem.available_kb, 250);
    assert_eq!(mem.used_kb(), 750);
    assert_eq!(mem.swap_used_kb(), 50);
    assert!((mem.used_percent() - 75.0).abs() < 0.001);
}

#[test]
fn falls_back_when_available_is_missing() {
    let text = "MemTotal: 1000 kB\nMemFree: 100 kB\nBuffers: 50 kB\nCached: 150 kB\n";
    let mem = MemInfo::from_reader(Cursor::new(text)).unwrap();
    assert_eq!(mem.available_kb, 300);
    assert_eq!(mem.used_kb(), 700);
}

#[test]
fn classifies_threshold_boundaries() {
    assert_eq!(classify(10.0, 80.0, 95.0), Level::Ok);
    assert_eq!(classify(80.0, 80.0, 95.0), Level::Warn);
    assert_eq!(classify(95.0, 80.0, 95.0), Level::Critical);
}

#[test]
fn parses_cli_thresholds() {
    let args = vec![
        "--warn".to_string(),
        "80".to_string(),
        "--crit".to_string(),
        "95".to_string(),
        "--json".to_string(),
    ];
    match parse_args(args).unwrap() {
        Command::Run(config) => {
            assert_eq!(config.warn_percent, 80.0);
            assert_eq!(config.crit_percent, 95.0);
            assert!(config.json);
        }
        Command::Help => panic!("expected run command"),
    }
}

#[test]
fn rejects_invalid_thresholds() {
    assert!(parse_args(vec!["--warn".to_string(), "101".to_string()]).is_err());
    assert!(validate_thresholds(96.0, 95.0).is_err());
}

#[test]
fn evaluates_fixture_and_renders_json() {
    let path = fixture(
        "MemTotal: 1000 kB\nMemAvailable: 40 kB\nSwapTotal: 200 kB\nSwapFree: 150 kB\n",
    );
    let config = Config {
        meminfo_path: path.clone(),
        warn_percent: 90.0,
        crit_percent: 95.0,
        json: false,
    };
    let (mem, level) = evaluate(&config).unwrap();
    assert_eq!(level, Level::Critical);
    assert_eq!(mem.swap_used_kb(), 50);
    let json = render_json(&mem, level, config.warn_percent, config.crit_percent);
    assert!(json.contains(r#""level":"critical""#));
    let _ = fs::remove_file(path);
}
