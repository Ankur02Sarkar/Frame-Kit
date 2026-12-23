//! Setup-checklist statuses shown on Home and in onboarding.
//!
//! Phase 1 wires the real app states where available (all three setup items are genuinely not
//! installed/connected yet). Phase 2/3/6 replace these defaults with real detectors.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupItemKind {
    VideoEngine,
    Agent,
    Voice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetupItem {
    pub kind: SetupItemKind,
    pub label: &'static str,
    pub detail: &'static str,
    pub phase: u8,
    pub ready: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupStatus {
    pub video_engine: SetupItem,
    pub agent: SetupItem,
    pub voice: SetupItem,
}

impl SetupStatus {
    /// Honest Phase 1 status: nothing is installed or connected yet.
    pub fn phase1_stub() -> Self {
        Self {
            video_engine: SetupItem {
                kind: SetupItemKind::VideoEngine,
                label: "Video engine",
                detail: "Chrome and FFmpeg arrive in Phase 2",
                phase: 2,
                ready: false,
            },
            agent: SetupItem {
                kind: SetupItemKind::Agent,
                label: "Agent",
                detail: "Connect OpenCode, Claude Code, Antigravity or Codex in Phase 3",
                phase: 3,
                ready: false,
            },
            voice: SetupItem {
                kind: SetupItemKind::Voice,
                label: "Voice",
                detail: "Kokoro local TTS arrives in Phase 6",
                phase: 6,
                ready: false,
            },
        }
    }

    pub fn items(&self) -> [SetupItem; 3] {
        [self.video_engine, self.agent, self.voice]
    }

    pub fn ready_count(&self) -> usize {
        self.items().iter().filter(|item| item.ready).count()
    }
}

impl Default for SetupStatus {
    fn default() -> Self {
        Self::phase1_stub()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase1_stub_is_explicitly_all_unready() {
        let status = SetupStatus::phase1_stub();
        assert_eq!(status.ready_count(), 0);
        assert_eq!(status.items().len(), 3);
        assert!(status.items().iter().all(|item| !item.ready));
        assert_eq!(status.video_engine.phase, 2);
        assert_eq!(status.agent.phase, 3);
        assert_eq!(status.voice.phase, 6);
    }
}
