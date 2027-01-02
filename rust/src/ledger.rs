//! What the tray mark means, and the words beside it. The ledger of
//! `cadent/tray.py`, ported.
//!
//! The mark asks for attention whenever Cadent is not at full capability, and
//! stops when the fault is fixed. The header line is what makes a mark with
//! three shapes safe: it names the mode, and it is the only place that can
//! state a combination, such as paused with a failed model.

use crate::tray::Mark;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fault {
    SetupUnfinished,
    ModelFailed,
    CleanupFailed,
    EngineOnCpu,
    ConfigUnreadable,
    PermissionNeeded,
    HotkeyUnavailable,
}

impl Fault {
    fn words(self) -> &'static str {
        match self {
            Fault::SetupUnfinished => "setup unfinished",
            Fault::ModelFailed => "speech model failed",
            Fault::CleanupFailed => "cleanup unavailable",
            Fault::EngineOnCpu => "speech engine rebuilding on CPU",
            Fault::ConfigUnreadable => "config.json couldn't be read",
            Fault::PermissionNeeded => "permission needed",
            Fault::HotkeyUnavailable => "hotkey unavailable on this desktop",
        }
    }
}

#[derive(Default)]
pub struct Ledger {
    faults: Vec<Fault>,
    activity: Option<String>,
}

impl Ledger {
    pub fn set_fault(&mut self, fault: Fault, active: bool) {
        self.faults.retain(|f| *f != fault);
        if active {
            self.faults.push(fault);
            self.faults.sort();
        }
    }

    /// What Cadent is busy with, or `None`. A download is named here for as
    /// long as it runs, as a percentage.
    pub fn set_activity(&mut self, activity: Option<String>) {
        self.activity = activity;
    }

    pub fn download(what: &str, percent: u64) -> String {
        format!("downloading the {what}, {percent}%")
    }

    /// Paused outranks attention: while paused nothing is going to run, so a
    /// fault is not yet actionable, and the header still names it.
    pub fn mark(&self, paused: bool) -> Mark {
        if paused {
            Mark::Paused
        } else if self.faults.is_empty() {
            Mark::Ready
        } else {
            Mark::Attention
        }
    }

    fn concerns(&self) -> Vec<&'static str> {
        self.faults.iter().map(|f| f.words()).collect()
    }

    /// The disabled first line of the menu.
    pub fn status_line(&self, paused: bool, cleanup: bool) -> String {
        let mut parts = vec![
            if paused { "paused" } else { "ready" }.to_string(),
            if cleanup { "cleanup on" } else { "cleanup off" }.to_string(),
        ];
        parts.extend(self.concerns().into_iter().map(str::to_string));
        parts.extend(self.activity.clone());
        format!("Cadent — {}", parts.join(" · "))
    }

    pub fn tooltip(&self, paused: bool, cleanup: bool) -> String {
        let mode = if cleanup { "cleanup on" } else { "cleanup off" };
        let tail = match (self.mark(paused), &self.activity) {
            (Mark::Paused, _) => "paused".to_string(),
            (Mark::Attention, _) => self.concerns().join("; "),
            (Mark::Ready, Some(activity)) => activity.clone(),
            (Mark::Ready, None) => "hold the hotkey to dictate".to_string(),
        };
        format!("Cadent ({mode}) — {tail}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_follows_paused_then_faults() {
        let mut ledger = Ledger::default();
        assert_eq!(ledger.mark(false), Mark::Ready);
        ledger.set_fault(Fault::ModelFailed, true);
        assert_eq!(ledger.mark(false), Mark::Attention);
        assert_eq!(ledger.mark(true), Mark::Paused);
        assert_eq!(ledger.mark(false), Mark::Attention);
        ledger.set_fault(Fault::ModelFailed, false);
        assert_eq!(ledger.mark(false), Mark::Ready);
        ledger.set_activity(Some(Ledger::download("speech model", 16)));
        assert_eq!(ledger.mark(false), Mark::Ready);
    }

    #[test]
    fn the_header_states_what_the_mark_cannot() {
        let mut ledger = Ledger::default();
        assert_eq!(ledger.status_line(false, false), "Cadent — ready · cleanup off");
        assert_eq!(ledger.status_line(true, true), "Cadent — paused · cleanup on");
        ledger.set_fault(Fault::CleanupFailed, true);
        ledger.set_fault(Fault::ModelFailed, true);
        ledger.set_fault(Fault::ModelFailed, true);
        assert_eq!(
            ledger.status_line(true, false),
            "Cadent — paused · cleanup off · speech model failed · cleanup unavailable"
        );
        ledger.set_activity(Some(Ledger::download("speech model", 16)));
        assert_eq!(
            ledger.status_line(false, false),
            "Cadent — ready · cleanup off · speech model failed · cleanup unavailable · downloading the speech model, 16%"
        );
    }

    #[test]
    fn the_tooltip_carries_the_mode_and_one_other_thing() {
        let mut ledger = Ledger::default();
        assert_eq!(
            ledger.tooltip(false, false),
            "Cadent (cleanup off) — hold the hotkey to dictate"
        );
        assert_eq!(ledger.tooltip(true, true), "Cadent (cleanup on) — paused");
        ledger.set_activity(Some(Ledger::download("cleanup model", 40)));
        assert_eq!(
            ledger.tooltip(false, true),
            "Cadent (cleanup on) — downloading the cleanup model, 40%"
        );
        ledger.set_fault(Fault::EngineOnCpu, true);
        ledger.set_fault(Fault::ConfigUnreadable, true);
        assert_eq!(
            ledger.tooltip(false, false),
            "Cadent (cleanup off) — speech engine rebuilding on CPU; config.json couldn't be read"
        );
        ledger.set_fault(Fault::EngineOnCpu, false);
        ledger.set_fault(Fault::ConfigUnreadable, false);
        ledger.set_activity(None);
        assert_eq!(
            ledger.tooltip(false, false),
            "Cadent (cleanup off) — hold the hotkey to dictate"
        );
    }
}
