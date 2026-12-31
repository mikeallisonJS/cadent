//! A model download as a pane shows it: a bar, a caption and a button that
//! starts it or stops it. Settings and the wizard show the same thing, fed
//! by the same messages from the resident process, which owns the download.

pub const DOWNLOAD: &str = "Download model";
pub const CANCEL_DOWNLOAD: &str = "Cancel download";
pub const CANCELLING: &str = "Cancelling the download…";
pub const CANCELLED: &str = "Download cancelled.";
pub const READY: &str = "Speech model ready.";

const MB: u64 = 1_000_000;
const GB: u64 = 1_000 * MB;

fn size(bytes: u64, unit: u64) -> String {
    if unit == GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else {
        format!("{} MB", (bytes as f64 / MB as f64).round())
    }
}

/// "130 MB of 793 MB": both halves in the unit the total calls for.
pub fn caption(done: u64, total: u64) -> String {
    let unit_for = |bytes: u64| if bytes >= GB { GB } else { MB };
    if total == 0 {
        return size(done, unit_for(done));
    }
    let unit = unit_for(total);
    format!("{} of {}", size(done, unit), size(total, unit))
}

/// Clamped: a resume can over-count, and 104% reads as a bug.
pub fn percent(done: u64, total: u64) -> u64 {
    done.saturating_mul(100).checked_div(total).unwrap_or(0).min(100)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DownloadState {
    pub downloading: bool,
    pub cancelling: bool,
    pub failed: bool,
    pub done: u64,
    pub total: u64,
    /// How the last download ended, until another begins.
    pub outcome: String,
}

/// What the button was pressed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressed {
    Start,
    Cancel,
    Nothing,
}

impl DownloadState {
    /// The button: start when idle, cancel when running, nothing while a
    /// cancel is already on its way.
    pub fn press(&mut self) -> Pressed {
        if !self.downloading {
            self.started();
            return Pressed::Start;
        }
        if self.cancelling {
            return Pressed::Nothing;
        }
        self.cancelling = true;
        Pressed::Cancel
    }

    /// A download is under way: asked for here, or begun before this window
    /// opened and found running.
    pub fn started(&mut self) {
        *self = DownloadState {
            downloading: true,
            ..DownloadState::default()
        };
    }

    pub fn progress(&mut self, done: u64, total: u64) {
        if self.downloading {
            self.done = done;
            self.total = total;
        }
    }

    pub fn finished(&mut self, ok: bool, detail: &str) {
        self.settle(
            ok,
            if ok {
                READY.to_string()
            } else {
                format!("Download failed: {detail}")
            },
        );
    }

    pub fn cancelled(&mut self) {
        self.settle(false, CANCELLED.to_string());
    }

    fn settle(&mut self, ok: bool, outcome: String) {
        *self = DownloadState {
            failed: !ok,
            outcome,
            ..DownloadState::default()
        };
    }

    /// The model was changed: what the last download came to no longer
    /// describes anything.
    pub fn forget(&mut self) {
        if !self.downloading {
            *self = DownloadState::default();
        }
    }

    pub fn button(&self) -> &'static str {
        if self.downloading {
            CANCEL_DOWNLOAD
        } else {
            DOWNLOAD
        }
    }

    pub fn percent(&self) -> u64 {
        percent(self.done, self.total)
    }

    /// What a screen reader is told: that a download began, that it is being
    /// stopped, and how it ended. Never the running total, which changes
    /// several times a second.
    pub fn alert(&self) -> String {
        if self.cancelling {
            CANCELLING.to_string()
        } else if self.downloading {
            crate::announce::DOWNLOADING.to_string()
        } else {
            self.outcome.clone()
        }
    }

    pub fn status(&self) -> String {
        if self.cancelling {
            CANCELLING.to_string()
        } else if self.downloading {
            format!("Downloading… {}", caption(self.done, self.total))
        } else {
            self.outcome.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_halves_of_the_caption_use_the_totals_unit() {
        assert_eq!(caption(130_000_000, 793_000_000), "130 MB of 793 MB");
        assert_eq!(caption(130_000_000, 3_100_000_000), "0.1 GB of 3.1 GB");
        assert_eq!(caption(5_400_000, 0), "5 MB");
        assert_eq!(caption(2_500_000_000, 0), "2.5 GB");
    }

    #[test]
    fn the_percentage_never_passes_a_hundred() {
        assert_eq!(percent(0, 0), 0);
        assert_eq!(percent(50, 200), 25);
        assert_eq!(percent(208, 200), 100);
    }

    #[test]
    fn a_screen_reader_is_told_the_start_the_stop_and_the_end_and_never_the_running_total() {
        let mut state = DownloadState::default();
        assert_eq!(state.alert(), "");
        state.press();
        assert_eq!(state.alert(), crate::announce::DOWNLOADING);
        state.progress(130_000_000, 793_000_000);
        state.progress(260_000_000, 793_000_000);
        assert_eq!(state.alert(), crate::announce::DOWNLOADING);
        state.press();
        assert_eq!(state.alert(), CANCELLING);
        state.cancelled();
        assert_eq!(state.alert(), CANCELLED);
    }

    #[test]
    fn the_button_starts_then_cancels_then_waits() {
        let mut state = DownloadState::default();
        assert_eq!(state.button(), DOWNLOAD);
        assert_eq!(state.press(), Pressed::Start);
        assert_eq!(state.button(), CANCEL_DOWNLOAD);
        state.progress(130_000_000, 793_000_000);
        assert_eq!(state.status(), "Downloading… 130 MB of 793 MB");
        assert_eq!(state.percent(), 16);
        assert_eq!(state.press(), Pressed::Cancel);
        assert_eq!(state.status(), CANCELLING);
        assert_eq!(state.press(), Pressed::Nothing);
        state.cancelled();
        assert_eq!(state.status(), CANCELLED);
        assert!(state.failed && !state.downloading && !state.cancelling);
    }

    #[test]
    fn an_end_is_ready_or_says_what_failed() {
        let mut state = DownloadState::default();
        state.started();
        state.finished(true, "");
        assert_eq!(state.status(), READY);
        assert!(!state.failed);
        state.started();
        assert_eq!(state.status(), "Downloading… 0 MB");
        state.finished(false, "no route to host");
        assert_eq!(state.status(), "Download failed: no route to host");
        assert!(state.failed);
    }

    #[test]
    fn progress_with_nothing_running_is_ignored_and_a_new_model_forgets_the_last_end() {
        let mut state = DownloadState::default();
        state.progress(5, 10);
        assert_eq!(state.done, 0);
        state.started();
        state.finished(false, "x");
        state.forget();
        assert_eq!(state, DownloadState::default());
        state.started();
        state.forget();
        assert!(state.downloading, "a running download is not forgotten");
    }
}
