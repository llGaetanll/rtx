use std::collections::HashMap;
use std::error::Error;
use std::io::IsTerminal;
use std::path::Path;
use std::process::Command;

use rtx_bench::Percentiles;

/// Directory benchmark results are read from.
const BENCH_RESULTS_DIR: &str = "bench/results";

/// Terminal escape that dims text.
const DIM: &str = "\x1b[2m";

/// Terminal escape that restores normal text.
const RESET: &str = "\x1b[0m";

/// One benchmark run as a row of the table.
struct Row {
    sha: String,
    benchmark: String,
    size: String,
    samples: String,
    bounces: String,
    frames: String,
    percentiles: Percentiles,

    /// How many commits are newer than this run's, or `None` if git does not know the
    /// commit.
    age: Option<usize>,
}

impl Row {
    /// The text columns, matching `TEXT_HEADERS`.
    fn cells(&self) -> [&str; 6] {
        [
            &self.sha,
            &self.benchmark,
            &self.size,
            &self.samples,
            &self.bounces,
            &self.frames,
        ]
    }

    /// The time columns, matching `TIME_HEADERS`.
    fn times(&self) -> [u64; 7] {
        let p = &self.percentiles;
        [p.min, p.p1, p.p25, p.p50, p.p75, p.p99, p.max]
    }
}

const TEXT_HEADERS: [&str; 6] = ["sha", "benchmark", "size", "spp", "bnc", "frames"];
const TIME_HEADERS: [&str; 7] = ["min", "p1", "p25", "p50", "p75", "p99", "max"];

/// Each commit's position in the repository's history, counting from the newest. Empty
/// if git fails.
fn commit_ages() -> HashMap<String, usize> {
    let output = Command::new("git")
        .args(["rev-list", "--topo-order", "--all"])
        .output();

    let stdout = match output {
        Ok(out) if out.status.success() => out.stdout,
        _ => return HashMap::new(),
    };

    String::from_utf8_lossy(&stdout)
        .lines()
        .enumerate()
        .map(|(age, sha)| (short_sha(sha.trim()), age))
        .collect()
}

/// The abbreviated form of a commit that results are stored under.
fn short_sha(sha: &str) -> String {
    sha.chars().take(7).collect()
}

/// Print a table of all benchmark results, from the oldest commit to the newest.
pub fn run_stats() -> Result<(), Box<dyn Error>> {
    let dir = Path::new(BENCH_RESULTS_DIR);
    if !dir.exists() {
        return Err(format!("{BENCH_RESULTS_DIR}/ not found. Run some benchmarks first.").into());
    }

    let data = rtx_bench::load_all_benchmarks(dir)?;
    let ages = commit_ages();

    let mut rows: Vec<Row> = Vec::new();
    for benchmark in &data {
        for run in &benchmark.runs {
            let Some(percentiles) = Percentiles::from_frames(&run.frames) else {
                continue;
            };
            let [width, height] = run.metadata.resolution;

            rows.push(Row {
                age: ages.get(&run.sha).copied(),
                sha: run.sha.clone(),
                benchmark: benchmark.name.clone(),
                size: format!("{width}x{height}"),
                samples: run.metadata.samples.to_string(),
                bounces: run.metadata.bounces.to_string(),
                frames: run.frames.len().to_string(),
                percentiles,
            });
        }
    }

    if rows.is_empty() {
        return Err(format!("No benchmark data found in {BENCH_RESULTS_DIR}/").into());
    }

    rows.sort_by(|a, b| match (a.age, b.age) {
        (Some(x), Some(y)) => y.cmp(&x).then_with(|| a.benchmark.cmp(&b.benchmark)),
        (None, None) => a
            .sha
            .cmp(&b.sha)
            .then_with(|| a.benchmark.cmp(&b.benchmark)),
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
    });

    print_table(&rows);

    Ok(())
}

/// Print rows with aligned columns, dimming those with unknown commits.
fn print_table(rows: &[Row]) {
    let times: Vec<[u64; 7]> = rows.iter().map(Row::times).collect();

    let text_widths: Vec<usize> = TEXT_HEADERS
        .iter()
        .enumerate()
        .map(|(i, header)| {
            rows.iter()
                .map(|row| row.cells()[i].len())
                .chain([header.len()])
                .max()
                .unwrap_or(0)
        })
        .collect();

    let time_widths: Vec<usize> = TIME_HEADERS
        .iter()
        .enumerate()
        .map(|(i, header)| {
            times
                .iter()
                .map(|row| count_digits(row[i]))
                .chain([header.len()])
                .max()
                .unwrap_or(0)
        })
        .collect();

    let mut header = String::new();
    for (i, label) in TEXT_HEADERS.iter().enumerate() {
        let aligned = if i == 0 || i == 1 || i == 2 {
            format!("{label:<width$}", width = text_widths[i])
        } else {
            format!("{label:>width$}", width = text_widths[i])
        };
        header.push_str(&aligned);
        header.push_str("  ");
    }
    for (i, label) in TIME_HEADERS.iter().enumerate() {
        header.push_str(&format!("{label:>width$}", width = time_widths[i]));
        if i + 1 < TIME_HEADERS.len() {
            header.push_str("  ");
        }
    }
    println!("{header}");

    let dim = std::io::stdout().is_terminal();

    for (row, times) in rows.iter().zip(&times) {
        let mut line = String::new();

        for (i, cell) in row.cells().iter().enumerate() {
            let aligned = if i == 0 || i == 1 || i == 2 {
                format!("{cell:<width$}", width = text_widths[i])
            } else {
                format!("{cell:>width$}", width = text_widths[i])
            };
            line.push_str(&aligned);
            line.push_str("  ");
        }
        for (i, time) in times.iter().enumerate() {
            line.push_str(&format!("{time:>width$}", width = time_widths[i]));
            if i + 1 < times.len() {
                line.push_str("  ");
            }
        }

        if row.age.is_none() && dim {
            println!("{DIM}{line}{RESET}");
        } else {
            println!("{line}");
        }
    }
}

fn count_digits(value: u64) -> usize {
    value.to_string().len()
}
