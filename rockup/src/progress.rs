//! Install progress on stderr, in the style of `rock`'s build status lines:
//! a marker, a short label, the subject, then dimmed details.

use std::{
    fmt,
    io::{self, IsTerminal, Write},
    time::{Duration, Instant},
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

/// A byte count abbreviated in binary units, such as `45.2M`.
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

/// The live download line, redrawn in place on an interactive stderr.
pub(crate) struct Meter {
    color: bool,
    /// Recent `(time, bytes received)` samples for the current speed.
    samples: std::collections::VecDeque<(Instant, u64)>,
    drawn: Option<Instant>,
}

/// The window the current speed averages over, as curl's meter does.
const SPEED_WINDOW: Duration = Duration::from_secs(5);
const REDRAW: Duration = Duration::from_millis(100);

impl Meter {
    pub(crate) fn new() -> Self {
        Self {
            color: color(),
            samples: Default::default(),
            drawn: None,
        }
    }

    pub(crate) fn update(&mut self, received: u64, total: Option<u64>) {
        let now = Instant::now();
        // A retry restarts the transfer.
        if self
            .samples
            .back()
            .is_some_and(|&(_, last)| received < last)
        {
            self.samples.clear();
        }
        self.samples.push_back((now, received));
        while self.samples.len() > 2 && now.duration_since(self.samples[1].0) >= SPEED_WINDOW {
            self.samples.pop_front();
        }
        if self
            .drawn
            .is_some_and(|drawn| now.duration_since(drawn) < REDRAW)
        {
            return;
        }
        self.drawn = Some(now);
        let (start, first) = self.samples[0];
        let elapsed = now.duration_since(start).as_secs_f64();
        let speed = (elapsed > 0.0).then(|| (received - first) as f64 / elapsed);
        let line = meter_line(received, total, speed, self.color);
        let mut stderr = io::stderr().lock();
        let _ = write!(stderr, "\r\x1b[2K{line}");
        let _ = stderr.flush();
    }

    /// Clears the line for the status line that replaces it.
    pub(crate) fn finish(self) {
        if self.drawn.is_some() {
            let mut stderr = io::stderr().lock();
            let _ = write!(stderr, "\r\x1b[2K");
            let _ = stderr.flush();
        }
    }
}

/// One frame of the download meter: `speed` is in bytes per second, if known.
pub(crate) fn meter_line(
    received: u64,
    total: Option<u64>,
    speed: Option<f64>,
    color: bool,
) -> String {
    let (rail, mut details) = match total.filter(|&total| total > 0) {
        Some(total) => {
            let received = received.min(total);
            let percent = (received * 100 / total) as usize;
            let filled = percent / 5;
            let rail = (0..20)
                .map(|index| match index.cmp(&filled) {
                    std::cmp::Ordering::Less => '━',
                    std::cmp::Ordering::Equal => '◆',
                    std::cmp::Ordering::Greater => '─',
                })
                .collect::<String>();
            (
                rail,
                format!("{percent:>3}% · {}/{}", size(received), size(total)),
            )
        }
        // Unknown size: no percentage to show.
        None => ("─".repeat(20), format!("{} received", size(received))),
    };
    if let Some(speed) = speed.filter(|speed| *speed >= 1.0) {
        details.push_str(&format!(" · {}/s", size(speed as u64)));
        if let Some(left) = total
            .and_then(|total| total.checked_sub(received))
            .filter(|&left| left > 0)
        {
            details.push_str(&format!(
                " · {} left",
                clock(Duration::from_secs_f64(left as f64 / speed))
            ));
        }
    }
    if color {
        format!("  \x1b[1;38;5;80m↓ {rail}\x1b[0m \x1b[2;38;5;245m{details}\x1b[0m")
    } else {
        format!("  ↓ {rail} {details}")
    }
}

/// A duration as `H:MM:SS`.
fn clock(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}
