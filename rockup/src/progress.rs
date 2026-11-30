//! Install progress on stderr, in the style of `rock`'s build status lines:
//! a marker, a short label, the subject, then dimmed details.

use std::{
    fmt,
    io::{self, IsTerminal, Write},
    time::Duration,
};

/// Whether stderr is a terminal that can redraw a live line.
pub(crate) fn interactive() -> bool {
    io::stderr().is_terminal() && std::env::var_os("TERM").is_none_or(|term| term != "dumb")
}

pub(crate) fn color() -> bool {
    interactive() && std::env::var_os("NO_COLOR").is_none()
}

/// Prints one status line, such as `  ✓ install stable · ~/.rockup/...`.
pub(crate) fn status(marker: &str, label: &str, subject: &str, details: fmt::Arguments<'_>) {
    let stderr = io::stderr();
    let mut stderr = stderr.lock();
    // Reporting must not turn a successful install into a failure.
    let _ = write!(stderr, "{}", if interactive() { "\r\x1b[2K" } else { "" });
    let _ = write_status(&mut stderr, color(), marker, label, subject, details);
}

pub(crate) fn write_status(
    writer: &mut impl Write,
    color: bool,
    marker: &str,
    label: &str,
    subject: &str,
    details: fmt::Arguments<'_>,
) -> io::Result<()> {
    if color {
        writeln!(
            writer,
            "  \x1b[1;38;5;80m{marker} {label:<7}\x1b[0m \x1b[1;38;5;147m{subject}\x1b[0m \x1b[2;38;5;245m{details}\x1b[0m",
        )
    } else {
        writeln!(writer, "  {marker} {label:<7} {subject} {details}")
    }
}

/// A byte count as curl abbreviates it, such as `45.2M`.
pub(crate) fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["k", "M", "G", "T"];
    if bytes < 1024 {
        return format!("{bytes}B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1}{}", UNITS[unit])
}

pub(crate) fn seconds(elapsed: Duration) -> String {
    format!("{:.1}s", elapsed.as_secs_f64())
}

/// What a line of curl's progress output becomes.
#[derive(Debug, PartialEq)]
pub(crate) enum MeterLine {
    /// Headers and the empty rows curl prints before the transfer starts.
    Skip,
    /// The live meter, redrawn in place.
    Meter(String),
    /// A curl error or retry notice, kept on its own line.
    Message(String),
}

/// Turns one row of curl's standard meter into the live download line.
pub(crate) fn meter_line(line: &[u8], color: bool) -> MeterLine {
    let text = String::from_utf8_lossy(line);
    let fields: Vec<_> = text.split_whitespace().collect();
    if fields.is_empty() || text.contains("% Total") || text.contains("Dload  Upload") {
        return MeterLine::Skip;
    }
    // curl's meter: total %, total, received %, received, sent %, sent,
    // average download, average upload, total, spent and left times, current
    // speed. Some curl versions leave the three times blank before the
    // transfer starts, producing nine zero fields instead of twelve.
    if fields.len() == 9 && fields.iter().all(|field| *field == "0") {
        return MeterLine::Skip;
    }
    let Some(percent) = (fields.len() == 12)
        .then(|| fields[2].parse::<usize>().ok())
        .flatten()
        .filter(|percent| *percent <= 100)
    else {
        return MeterLine::Message(text.trim_end().to_string());
    };
    let (received, total, speed, left) = (fields[3], fields[1], fields[11], fields[10]);
    let (rail, amount) = if total == "0" {
        // Unknown size: no percentage to show.
        ("─".repeat(20), format!("{received} received"))
    } else {
        let filled = percent / 5;
        let rail = (0..20)
            .map(|index| match index.cmp(&filled) {
                std::cmp::Ordering::Less => '━',
                std::cmp::Ordering::Equal => '◆',
                std::cmp::Ordering::Greater => '─',
            })
            .collect::<String>();
        (rail, format!("{percent:>3}% · {received}/{total}"))
    };
    let mut details = format!("{amount} · {speed}/s");
    if !left.starts_with('-') && left != "0:00:00" {
        details.push_str(&format!(" · {left} left"));
    }
    MeterLine::Meter(if color {
        format!("  \x1b[1;38;5;80m↓ {rail}\x1b[0m \x1b[2;38;5;245m{details}\x1b[0m")
    } else {
        format!("  ↓ {rail} {details}")
    })
}
