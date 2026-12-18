//! Command-line interface and configuration resolution.

use crate::civitai_download::log;
use anyhow::{Result, bail};
use clap::Parser;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;

#[derive(Parser, Debug, Clone)]
#[command(
    name = "civitai",
    version,
    about = "Download images and videos from CivitAI",
    allow_negative_numbers = false
)]
pub struct Cli {
    /// Enable verbose debug logging.
    #[arg(long)]
    pub debug: bool,

    /// HTTP request timeout in seconds.
    #[arg(long, default_value_t = 60)]
    pub timeout: u64,

    /// Image quality: 1 = SD, 2 = HD.
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=2))]
    pub quality: Option<u8>,

    /// Allow re-downloading tracked items: 1 = Yes, 2 = No.
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(1..=2))]
    pub redownload: u8,

    /// Download mode: 1 = user, 2 = model ID, 3 = tag search, 4 = model version ID.
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=4))]
    pub mode: Option<u8>,

    /// Tag(s) for mode 3 (comma-separated).
    #[arg(long)]
    pub tags: Option<String>,

    /// Disable the prompt tag check (y/n) in modes 1 (with filter tags), 3 and 4.
    #[arg(long = "disable_prompt_check", default_value = "n", value_parser = ["y", "n"])]
    pub disable_prompt_check: String,

    /// Username(s) for mode 1 (comma-separated).
    #[arg(long)]
    pub username: Option<String>,

    /// Model ID(s) for mode 2 (comma-separated, numeric).
    #[arg(long = "model_id")]
    pub model_id: Option<String>,

    /// Model version ID(s) for mode 4 (comma-separated, numeric).
    #[arg(long = "model_version_id")]
    pub model_version_id: Option<String>,

    /// Filter by tag(s) in modes 1 and 4 (comma-separated).
    #[arg(long = "filter_tags")]
    pub filter_tags: Option<String>,

    /// Base directory for downloads.
    #[arg(long = "output_dir", default_value = "image_downloads")]
    pub output_dir: PathBuf,

    /// Maximum concurrent downloads/API calls.
    #[arg(long = "semaphore_limit", default_value_t = 5)]
    pub semaphore_limit: usize,

    /// Disable sorting images into model subfolders.
    #[arg(long = "no_sort")]
    pub no_sort: bool,

    /// Approximate maximum length for file paths.
    #[arg(long = "max_path", default_value_t = 240)]
    pub max_path: usize,

    /// Number of retries for failed requests.
    #[arg(long, default_value_t = 5)]
    pub retries: u32,

    /// Maximum number of images to download (default: unlimited).
    #[arg(long = "max_images")]
    pub max_images: Option<u64>,

    /// Maximum number of API pages to retrieve per pass (default: unlimited).
    #[arg(long = "max_pages", value_parser = clap::value_parser!(u64).range(1..))]
    pub max_pages: Option<u64>,

    /// Maximum images per model during tag searches (default: unlimited).
    #[arg(long = "max_per_model")]
    pub max_per_model: Option<u64>,

    /// Skip video files, download images only.
    #[arg(long = "no_videos")]
    pub no_videos: bool,

    /// Skip images, download video files only.
    #[arg(long = "videos_only")]
    pub videos_only: bool,

    /// Enable deep scan for users exceeding the 50K API pagination cap.
    #[arg(long = "deep_scan")]
    pub deep_scan: bool,

    /// Path to the tracking SQLite database.
    #[arg(long = "db_path", hide = true)]
    pub db_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Sd,
    Hd,
}

impl Quality {
    pub fn as_str(self) -> &'static str {
        match self {
            Quality::Sd => "SD",
            Quality::Hd => "HD",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Username,
    ModelId,
    Tag,
    ModelVersion,
}

impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Mode::Username => "username",
            Mode::ModelId => "model",
            Mode::Tag => "tag",
            Mode::ModelVersion => "modelVersion",
        }
    }

    pub fn folder_name(self) -> &'static str {
        match self {
            Mode::Username => "Username_Search",
            Mode::ModelId => "Model_ID_Search",
            Mode::Tag => "Model_Tag_Search",
            Mode::ModelVersion => "Model_Version_ID_Search",
        }
    }

    pub fn from_number(n: u8) -> Option<Self> {
        match n {
            1 => Some(Mode::Username),
            2 => Some(Mode::ModelId),
            3 => Some(Mode::Tag),
            4 => Some(Mode::ModelVersion),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub timeout: u64,
    pub quality: Quality,
    pub allow_redownload: bool,
    pub mode: Mode,
    pub identifiers: Vec<String>,
    pub filter_tags: Option<Vec<String>>,
    pub disable_prompt_check: bool,
    pub output_dir: PathBuf,
    pub semaphore_limit: usize,
    pub no_sort: bool,
    pub skip_videos: bool,
    pub videos_only: bool,
    pub max_path_length: usize,
    pub num_retries: u32,
    pub api_retries: u32,
    pub max_images: Option<u64>,
    pub max_pages: Option<u64>,
    pub max_per_model: Option<u64>,
    pub deep_scan: bool,
    pub db_path: PathBuf,
    pub provided_args: Vec<&'static str>,
}

impl Config {
    /// Build a configuration with defaults for programmatic use.
    pub fn new(mode: Mode, identifiers: Vec<String>) -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self {
            timeout: 60,
            quality: Quality::Sd,
            allow_redownload: false,
            mode,
            identifiers,
            filter_tags: None,
            disable_prompt_check: false,
            output_dir: cwd.join("image_downloads"),
            semaphore_limit: 5,
            no_sort: false,
            skip_videos: false,
            videos_only: false,
            max_path_length: 240,
            num_retries: 5,
            api_retries: 10,
            max_images: None,
            max_pages: None,
            max_per_model: None,
            deep_scan: false,
            db_path: cwd.join("tracking_database.sqlite"),
            provided_args: Vec::new(),
        }
    }
}

fn read_line(prompt: &str) -> Result<String> {
    print!("{prompt}");
    std::io::stdout().flush()?;
    let mut line = String::new();
    let n = std::io::stdin().read_line(&mut line)?;
    if n == 0 {
        bail!("unexpected end of input");
    }
    Ok(line.trim().to_string())
}

fn split_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn split_tags(raw: &str) -> Vec<String> {
    split_csv(raw)
        .into_iter()
        .map(|t| t.replace(' ', "_"))
        .collect()
}

fn absolute(path: PathBuf) -> Result<PathBuf> {
    if path.is_absolute() {
        Ok(path)
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

fn prompt_positive(prompt: &str, default: Option<u64>) -> Result<u64> {
    loop {
        let input = read_line(prompt)?;
        if input.is_empty() {
            if let Some(d) = default {
                return Ok(d);
            }
            println!("Please enter a positive number.");
            continue;
        }
        match input.parse::<u64>() {
            Ok(v) if v > 0 => return Ok(v),
            _ => println!("Invalid input. Please enter a positive whole number."),
        }
    }
}

fn prompt_quality(interactive: bool, cli_quality: Option<u8>) -> Result<Quality> {
    match cli_quality {
        Some(2) => Ok(Quality::Hd),
        Some(1) => Ok(Quality::Sd),
        _ if interactive => loop {
            let input = read_line("Choose quality (1=SD, 2=HD) [default: 1]: ")?;
            match input.as_str() {
                "2" => return Ok(Quality::Hd),
                "1" | "" => return Ok(Quality::Sd),
                _ => println!("Invalid choice."),
            }
        },
        _ => Ok(Quality::Sd),
    }
}

fn prompt_redownload(interactive: bool, cli_redownload: u8) -> Result<bool> {
    if cli_redownload == 1 {
        return Ok(true);
    }
    if interactive {
        loop {
            let input = read_line("Allow re-downloading tracked items? (1=Yes, 2=No) [default: 2]: ")?;
            match input.as_str() {
                "1" => return Ok(true),
                "2" | "" => return Ok(false),
                _ => println!("Invalid choice."),
            }
        }
    }
    Ok(false)
}

fn prompt_semaphore(interactive: bool, cli_limit: usize) -> Result<usize> {
    if interactive {
        loop {
            let input = read_line(&format!(
                "Enter max concurrent downloads [default: 5]: "
            ))?;
            if input.is_empty() {
                return Ok(5);
            }
            match input.parse::<usize>() {
                Ok(v) if v > 0 => return Ok(v),
                _ => println!("Invalid input. Must be a positive number."),
            }
        }
    }
    Ok(if cli_limit == 0 { 5 } else { cli_limit })
}

fn prompt_mode(interactive: bool, cli_mode: Option<u8>) -> Result<Mode> {
    if let Some(n) = cli_mode {
        if let Some(mode) = Mode::from_number(n) {
            return Ok(mode);
        }
    }
    if interactive {
        loop {
            let input =
                read_line("Choose mode (1=user, 2=model ID, 3=tag search, 4=model version ID): ")?;
            if let Ok(n) = input.parse::<u8>() {
                if let Some(mode) = Mode::from_number(n) {
                    return Ok(mode);
                }
            }
            println!("Invalid choice.");
        }
    }
    bail!("mode (--mode) is required in non-interactive mode")
}

fn prompt_max_images(interactive: bool, cli_max: Option<u64>) -> Result<Option<u64>> {
    if cli_max.is_some() {
        return Ok(cli_max);
    }
    if interactive {
        loop {
            let input = read_line(
                "Limit number of images? (Enter number or press Enter for unlimited): ",
            )?;
            if input.is_empty() {
                return Ok(None);
            }
            match input.parse::<u64>() {
                Ok(v) if v > 0 => return Ok(Some(v)),
                _ => println!("Invalid input. Must be a positive number."),
            }
        }
    }
    Ok(None)
}

fn resolve_usernames(cli_username: Option<String>, interactive: bool) -> Result<Vec<String>> {
    if let Some(raw) = cli_username {
        let ids = split_csv(&raw);
        if !ids.is_empty() {
            return Ok(ids);
        }
    }
    if interactive {
        loop {
            let names = read_line("Enter username(s) (comma-separated): ")?;
            let ids = split_csv(&names);
            if !ids.is_empty() {
                return Ok(ids);
            }
            println!("Please enter at least one username.");
        }
    }
    bail!("username (--username) is required for mode 1")
}

fn resolve_numeric_ids(
    raw: Option<String>,
    interactive: bool,
    prompt: &str,
    flag: &str,
) -> Result<Vec<String>> {
    if let Some(value) = raw {
        let ids = split_csv(&value);
        if !ids.is_empty() && ids.iter().all(|i| i.chars().all(|c| c.is_ascii_digit())) {
            return Ok(ids);
        }
        bail!("Invalid {flag} provided: '{value}'. Must be numeric, comma-separated.");
    }
    if interactive {
        loop {
            let input = read_line(prompt)?;
            let ids = split_csv(&input);
            if ids.is_empty() {
                println!("Please enter at least one ID.");
                continue;
            }
            if ids.iter().all(|i| i.chars().all(|c| c.is_ascii_digit())) {
                return Ok(ids);
            }
            println!("Invalid input. Please enter numeric IDs only, separated by commas.");
        }
    }
    bail!("{flag} is required for this mode")
}

fn resolve_tags(cli_tags: Option<String>, interactive: bool) -> Result<Vec<String>> {
    let raw = if let Some(t) = cli_tags {
        if !t.trim().is_empty() {
            Some(t)
        } else {
            None
        }
    } else {
        None
    };
    let raw = match raw {
        Some(r) => r,
        None if interactive => loop {
            let input = read_line("Enter tags (comma-separated): ")?;
            if !input.is_empty() {
                break input;
            }
            println!("Please enter at least one tag.");
        },
        None => bail!("tags (--tags) are required for mode 3"),
    };
    let tags = split_tags(&raw);
    if tags.is_empty() {
        bail!("No valid tags provided.");
    }
    Ok(tags)
}

fn resolve_filter_tags(cli_tags: Option<String>, interactive: bool) -> Result<Option<Vec<String>>> {
    let raw = if let Some(t) = cli_tags {
        if !t.trim().is_empty() {
            Some(t)
        } else {
            None
        }
    } else if interactive {
        let input = read_line("Enter filter tag(s) (comma-separated, optional, press Enter to skip): ")?;
        if input.is_empty() {
            return Ok(None);
        }
        Some(input)
    } else {
        None
    };
    let Some(raw) = raw else { return Ok(None) };
    let tags = split_tags(&raw);
    if tags.is_empty() {
        Ok(None)
    } else {
        Ok(Some(tags))
    }
}

fn resolve_disable_prompt_check(
    cli_value: &str,
    interactive: bool,
    ask: bool,
) -> Result<bool> {
    if cli_value.eq_ignore_ascii_case("y") {
        return Ok(true);
    }
    if interactive && ask {
        loop {
            let input = read_line("Disable prompt check? (y/n) [default: n]: ")?;
            match input.to_lowercase().as_str() {
                "y" => return Ok(true),
                "n" | "" => return Ok(false),
                _ => println!("Invalid input. Please enter 'y' or 'n'."),
            }
        }
    }
    Ok(false)
}

/// Resolve CLI flags and interactive prompts into a complete configuration.
pub fn resolve(cli: Cli) -> Result<Config> {
    let interactive = cli.mode.is_none() && std::io::stdin().is_terminal();
    if cli.mode.is_none() && !interactive {
        bail!("mode (--mode) is required in non-interactive mode");
    }
    if cli.no_videos && cli.videos_only {
        bail!("--no_videos and --videos_only cannot be used together");
    }

    let timeout = if cli.timeout == 0 {
        log::warn("Invalid --timeout value; using default 60s.");
        60
    } else if interactive && cli.timeout == 60 {
        prompt_positive("Enter timeout value (seconds) [default: 60]: ", Some(60))?
    } else {
        cli.timeout
    };

    let quality = prompt_quality(interactive, cli.quality)?;
    let allow_redownload = prompt_redownload(interactive, cli.redownload)?;
    let skip_videos = if cli.videos_only {
        false
    } else if cli.no_videos {
        true
    } else if interactive {
        read_line("Skip video files? (y/n) [default: n]: ")?.eq_ignore_ascii_case("y")
    } else {
        false
    };
    let mode = prompt_mode(interactive, cli.mode)?;
    let semaphore_limit = prompt_semaphore(interactive, cli.semaphore_limit)?;
    let max_images = prompt_max_images(interactive, cli.max_images)?;

    let identifiers = match mode {
        Mode::Username => resolve_usernames(cli.username.clone(), interactive)?,
        Mode::ModelId => resolve_numeric_ids(
            cli.model_id.clone(),
            interactive,
            "Enter model ID(s) (numeric, comma-separated): ",
            "--model_id",
        )?,
        Mode::Tag => resolve_tags(cli.tags.clone(), interactive)?,
        Mode::ModelVersion => resolve_numeric_ids(
            cli.model_version_id.clone(),
            interactive,
            "Enter model version ID(s) (numeric, comma-separated): ",
            "--model_version_id",
        )?,
    };

    let filter_tags = if matches!(mode, Mode::Username | Mode::ModelVersion) {
        resolve_filter_tags(cli.filter_tags.clone(), interactive)?
    } else {
        None
    };

    let ask_disable_check = match mode {
        Mode::Tag => true,
        Mode::Username | Mode::ModelVersion => filter_tags.is_some(),
        Mode::ModelId => false,
    };
    let disable_prompt_check =
        resolve_disable_prompt_check(&cli.disable_prompt_check, interactive, ask_disable_check)?;

    let output_dir = absolute(cli.output_dir)?;
    let db_path = absolute(cli.db_path.unwrap_or_else(|| PathBuf::from("tracking_database.sqlite")))?;

    let mut provided_args = Vec::new();
    if cli.username.is_some() {
        provided_args.push("username");
    }
    if cli.model_id.is_some() {
        provided_args.push("model_id");
    }
    if cli.model_version_id.is_some() {
        provided_args.push("model_version_id");
    }
    if cli.tags.is_some() {
        provided_args.push("tags");
    }
    if cli.filter_tags.is_some() {
        provided_args.push("filter_tags");
    }
    if cli.disable_prompt_check.eq_ignore_ascii_case("y") {
        provided_args.push("disable_prompt_check");
    }

    let num_retries = cli.retries;
    let api_retries = num_retries.max(10);

    Ok(Config {
        timeout,
        quality,
        allow_redownload,
        mode,
        identifiers,
        filter_tags,
        disable_prompt_check,
        output_dir,
        semaphore_limit,
        no_sort: cli.no_sort,
        skip_videos,
        videos_only: cli.videos_only,
        max_path_length: cli.max_path,
        num_retries,
        api_retries,
        max_images,
        max_pages: cli.max_pages,
        max_per_model: cli.max_per_model,
        deep_scan: cli.deep_scan,
        db_path,
        provided_args,
    })
}

