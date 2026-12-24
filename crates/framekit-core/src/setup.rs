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
    /// Set when an installed component exists but failed integrity checks.
    pub needs_repair: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupStatus {
    pub video_engine: SetupItem,
    pub agent: SetupItem,
    pub voice: SetupItem,
}

impl SetupStatus {
    /// Honest current status: the video engine reflects real component state; agent and voice
    /// remain stubs until Phases 3 and 6.
    pub fn phase1_stub() -> Self {
        Self::from_video_engine(false)
    }

    pub fn from_video_engine(video_engine_ready: bool) -> Self {
        Self::from_states(video_engine_ready, false)
    }

    pub fn from_states(video_engine_ready: bool, agent_ready: bool) -> Self {
        Self::from_all(video_engine_ready, agent_ready, false)
    }

    pub fn from_all(video_engine_ready: bool, agent_ready: bool, voice_ready: bool) -> Self {
        Self {
            video_engine: SetupItem {
                kind: SetupItemKind::VideoEngine,
                label: "Video engine",
                detail: if video_engine_ready {
                    "Chrome and FFmpeg are installed — previews and exports are ready"
                } else {
                    "Install Chrome and FFmpeg to render previews and exports"
                },
                phase: 2,
                ready: video_engine_ready,
                needs_repair: false,
            },
            agent: SetupItem {
                kind: SetupItemKind::Agent,
                label: "Agent",
                detail: if agent_ready {
                    "A coding-agent harness is connected — pick a model in a project's agent dock"
                } else {
                    "Connect OpenCode, Claude Code, Antigravity or Codex in Agents"
                },
                phase: 3,
                ready: agent_ready,
                needs_repair: false,
            },
            voice: SetupItem {
                kind: SetupItemKind::Voice,
                label: "Voice",
                detail: if voice_ready {
                    "Kokoro local TTS is installed — generate voiceovers in Voices or the workspace"
                } else {
                    "Install Kokoro local TTS in Voices to generate voiceovers"
                },
                phase: 6,
                ready: voice_ready,
                needs_repair: false,
            },
        }
    }

    /// Marks the video engine as needing repair in Settings → Video engine.
    pub fn with_video_repair(mut self, repair: bool) -> Self {
        if repair && !self.video_engine.ready {
            self.video_engine.needs_repair = true;
            self.video_engine.detail =
                "A video engine component is damaged — repair Chrome/FFmpeg in Settings";
        }
        self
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
        let with_agent = SetupStatus::from_states(true, true);
        assert_eq!(with_agent.ready_count(), 2);
        assert!(with_agent.agent.ready);
        assert!(with_agent.agent.detail.contains("connected"));
        let all = SetupStatus::from_all(true, true, true);
        assert_eq!(all.ready_count(), 3);
        assert!(all.voice.ready);
        assert!(all.voice.detail.contains("Kokoro"));
        let repair = SetupStatus::from_all(false, false, false).with_video_repair(true);
        assert!(repair.video_engine.needs_repair);
        assert!(repair.video_engine.detail.contains("repair"));
        assert!(!repair.video_engine.ready);
    }
}
