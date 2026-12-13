use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemInfo {
    pub total_kb: u64,
    pub available_kb: u64,
    pub free_kb: u64,
    pub buffers_kb: u64,
    pub cached_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
}

impl MemInfo {
    pub fn from_path(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        Self::from_reader(BufReader::new(file))
    }

    pub fn from_reader<R: BufRead>(mut reader: R) -> io::Result<Self> {
        let mut fields = HashMap::new();
        let mut line = String::new();
        loop {
            line.clear();
            let read = reader.read_line(&mut line)?;
            if read == 0 {
                break;
            }
            let Some((key, rest)) = line.split_once(':') else {
                continue;
            };
            let key = key.trim();
            let Some(raw) = rest.split_whitespace().next() else {
                continue;
            };
            if let Ok(value) = raw.parse::<u64>() {
                fields.insert(key.to_string(), value);
            }
        }

        let total_kb = required(&fields, "MemTotal")?;
        let free_kb = fields.get("MemFree").copied().unwrap_or(0);
        let buffers_kb = fields.get("Buffers").copied().unwrap_or(0);
        let cached_kb = fields.get("Cached").copied().unwrap_or(0);
        let available_kb = fields
            .get("MemAvailable")
            .copied()
            .unwrap_or_else(|| free_kb.saturating_add(buffers_kb).saturating_add(cached_kb))
            .min(total_kb);
        let swap_total_kb = fields.get("SwapTotal").copied().unwrap_or(0);
        let swap_free_kb = fields
            .get("SwapFree")
            .copied()
            .unwrap_or(0)
            .min(swap_total_kb);

        Ok(Self {
            total_kb,
            available_kb,
            free_kb,
            buffers_kb,
            cached_kb,
            swap_total_kb,
            swap_free_kb,
        })
    }

    pub fn used_kb(&self) -> u64 {
        self.total_kb.saturating_sub(self.available_kb)
    }

    pub fn swap_used_kb(&self) -> u64 {
        self.swap_total_kb.saturating_sub(self.swap_free_kb)
    }

    pub fn used_percent(&self) -> f64 {
        if self.total_kb == 0 {
            0.0
        } else {
            self.used_kb() as f64 * 100.0 / self.total_kb as f64
        }
    }
}

fn required(fields: &HashMap<String, u64>, key: &str) -> io::Result<u64> {
    fields
        .get(key)
        .copied()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, format!("missing {key}")))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Ok,
    Warn,
    Critical,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Critical => "critical",
        }
    }

    pub fn exit_code(self) -> i32 {
        match self {
            Self::Ok => 0,
            Self::Warn => 1,
            Self::Critical => 2,
        }
    }
}

pub fn classify(percent: f64, warn: f64, crit: f64) -> Level {
    if percent >= crit {
        Level::Critical
    } else if percent >= warn {
        Level::Warn
    } else {
        Level::Ok
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub meminfo_path: PathBuf,
    pub warn_percent: f64,
    pub crit_percent: f64,
    pub json: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            meminfo_path: PathBuf::from("/proc/meminfo"),
            warn_percent: 90.0,
            crit_percent: 97.0,
            json: false,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Command {
    Run(Config),
    Help,
}

pub fn parse_args<I>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = String>,
{
    let mut config = Config::default();
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--json" => config.json = true,
            "--meminfo" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "--meminfo needs a path".to_string())?;
                config.meminfo_path = PathBuf::from(value);
            }
            "--warn" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "--warn needs a percent".to_string())?;
                config.warn_percent = parse_percent(&value, "--warn")?;
            }
            "--crit" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "--crit needs a percent".to_string())?;
                config.crit_percent = parse_percent(&value, "--crit")?;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    validate_thresholds(config.warn_percent, config.crit_percent)?;
    Ok(Command::Run(config))
}

fn parse_percent(value: &str, flag: &str) -> Result<f64, String> {
    let percent = value
        .parse::<f64>()
        .map_err(|_| format!("{flag} must be a number"))?;
    if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
        return Err(format!("{flag} must be between 0 and 100"));
    }
    Ok(percent)
}

pub fn validate_thresholds(warn: f64, crit: f64) -> Result<(), String> {
    if !warn.is_finite() || !crit.is_finite() {
        return Err("thresholds must be finite".to_string());
    }
    if !(0.0..=100.0).contains(&warn) || !(0.0..=100.0).contains(&crit) {
        return Err("thresholds must be between 0 and 100".to_string());
    }
    if warn > crit {
        return Err("warn threshold must not exceed crit threshold".to_string());
    }
    Ok(())
}

pub fn evaluate(config: &Config) -> io::Result<(MemInfo, Level)> {
    let mem = MemInfo::from_path(&config.meminfo_path)?;
    let level = classify(mem.used_percent(), config.warn_percent, config.crit_percent);
    Ok((mem, level))
}

pub fn render_human(mem: &MemInfo, level: Level, warn: f64, crit: f64) -> String {
    format!(
        "pressure={:.1}% level={} used={}kB total={}kB available={}kB swap_used={}kB warn={:.1}% crit={:.1}%",
        mem.used_percent(),
        level.as_str(),
        mem.used_kb(),
        mem.total_kb,
        mem.available_kb,
        mem.swap_used_kb(),
        warn,
        crit
    )
}

pub fn render_json(mem: &MemInfo, level: Level, warn: f64, crit: f64) -> String {
    format!(
        r#"{{"total_kb":{},"available_kb":{},"used_kb":{},"used_percent":{:.2},"swap_used_kb":{},"level":"{}","warn_percent":{:.2},"crit_percent":{:.2}}}"#,
        mem.total_kb,
        mem.available_kb,
        mem.used_kb(),
        mem.used_percent(),
        mem.swap_used_kb(),
        level.as_str(),
        warn,
        crit
    )
}

pub fn print_help() {
    println!("Usage: meminfo [--meminfo PATH] [--warn PERCENT] [--crit PERCENT] [--json]");
    println!();
    println!("Reads Linux memory fields and exits 0 for ok, 1 for warn, 2 for critical.");
}

pub fn run<I>(args: I) -> i32
where
    I: IntoIterator<Item = String>,
{
    let mut args = args.into_iter();
    let _program = args.next();
    match parse_args(args) {
        Ok(Command::Help) => {
            print_help();
            0
        }
        Ok(Command::Run(config)) => match evaluate(&config) {
            Ok((mem, level)) => {
                if config.json {
                    println!(
                        "{}",
                        render_json(&mem, level, config.warn_percent, config.crit_percent)
                    );
                } else {
                    println!(
                        "{}",
                        render_human(&mem, level, config.warn_percent, config.crit_percent)
                    );
                }
                level.exit_code()
            }
            Err(err) => {
                eprintln!("meminfo: {err}");
                3
            }
        },
        Err(err) => {
            eprintln!("meminfo: {err}");
            eprintln!("try: meminfo --help");
            3
        }
    }
}
