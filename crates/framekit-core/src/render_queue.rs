//! Pure render-queue state machine shared by the workspace UI and tests.
//!
//! There is one global render slot. Preview requests coalesce per project: a newer edit cancels
//! an in-flight preview and becomes the single pending preview. Export requests take priority
//! over previews and are never cancelled by project edits.

use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderKind {
    Preview,
    Export,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderJobSpec {
    pub project_id: String,
    pub cache_key: String,
    /// Free-form payload interpreted by the desktop layer (e.g. serialized export settings).
    pub payload: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueJob {
    pub id: u64,
    pub kind: RenderKind,
    pub spec: RenderJobSpec,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueueAction {
    Start(QueueJob),
    Cancel { job_id: u64 },
}

#[derive(Clone, Debug, Default)]
pub struct RenderQueue {
    next_id: u64,
    active: Option<QueueJob>,
    cancel_requested: bool,
    pending_preview: Option<RenderJobSpec>,
    queued_exports: VecDeque<QueueJob>,
}

impl RenderQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active(&self) -> Option<&QueueJob> {
        self.active.as_ref()
    }

    pub fn is_cancelling(&self) -> bool {
        self.cancel_requested
    }

    pub fn pending_preview(&self) -> Option<&RenderJobSpec> {
        self.pending_preview.as_ref()
    }

    pub fn queued_export_count(&self) -> usize {
        self.queued_exports.len()
    }

    pub fn has_work(&self) -> bool {
        self.active.is_some() || self.pending_preview.is_some() || !self.queued_exports.is_empty()
    }

    /// Requests a preview for `project_id` at `cache_key`.
    pub fn request_preview(&mut self, project_id: &str, cache_key: &str) -> Vec<QueueAction> {
        // Already running the exact preview.
        if let Some(active) = &self.active
            && active.kind == RenderKind::Preview
            && !self.cancel_requested
            && active.spec.project_id == project_id
            && active.spec.cache_key == cache_key
        {
            self.pending_preview = None;
            return Vec::new();
        }
        let spec = RenderJobSpec {
            project_id: project_id.to_string(),
            cache_key: cache_key.to_string(),
            payload: String::new(),
        };
        if let Some(active) = &self.active {
            if active.kind == RenderKind::Preview {
                if self.cancel_requested {
                    // Already cancelling: just replace the pending preview so the latest wins.
                    self.pending_preview = Some(spec);
                    return Vec::new();
                }
                self.pending_preview = Some(spec);
                self.cancel_requested = true;
                return vec![QueueAction::Cancel { job_id: active.id }];
            }
            // Export is active; queue the preview behind it (edits keep replacing it).
            self.pending_preview = Some(spec);
            return Vec::new();
        }
        self.pending_preview = Some(spec);
        self.advance()
    }

    /// Queues an export. Preempts an in-flight preview; waits behind an active export.
    pub fn request_export(&mut self, spec: RenderJobSpec) -> Vec<QueueAction> {
        self.next_id += 1;
        let job = QueueJob {
            id: self.next_id,
            kind: RenderKind::Export,
            spec,
        };
        self.queued_exports.push_back(job);
        if let Some(active) = &self.active {
            if active.kind == RenderKind::Preview && !self.cancel_requested {
                self.cancel_requested = true;
                return vec![QueueAction::Cancel { job_id: active.id }];
            }
            return Vec::new();
        }
        self.advance()
    }

    /// Handles a finished job (success or failure). Returns the next action to run.
    pub fn on_finished(&mut self, job_id: u64) -> Vec<QueueAction> {
        if self.active.as_ref().is_some_and(|job| job.id == job_id) {
            self.active = None;
            self.cancel_requested = false;
        }
        self.advance()
    }

    /// Handles confirmation that the active job was cancelled.
    pub fn on_cancelled(&mut self, job_id: u64) -> Vec<QueueAction> {
        self.on_finished(job_id)
    }

    /// Cancels a specific export (active or queued). Preview jobs are unaffected.
    pub fn cancel_export(&mut self, job_id: u64) -> Vec<QueueAction> {
        if let Some(active) = &self.active
            && active.kind == RenderKind::Export
            && active.id == job_id
        {
            if self.cancel_requested {
                return Vec::new();
            }
            self.cancel_requested = true;
            return vec![QueueAction::Cancel { job_id }];
        }
        self.queued_exports.retain(|job| job.id != job_id);
        Vec::new()
    }

    /// Drops any pending preview for a project and cancels an in-flight preview for it.
    pub fn cancel_preview(&mut self, project_id: &str) -> Vec<QueueAction> {
        if self
            .pending_preview
            .as_ref()
            .is_some_and(|spec| spec.project_id == project_id)
        {
            self.pending_preview = None;
        }
        if let Some(active) = &self.active
            && active.kind == RenderKind::Preview
            && active.spec.project_id == project_id
            && !self.cancel_requested
        {
            self.cancel_requested = true;
            return vec![QueueAction::Cancel { job_id: active.id }];
        }
        Vec::new()
    }

    /// Drops queued and pending work (used when closing a project).
    pub fn clear(&mut self) -> Vec<QueueAction> {
        self.pending_preview = None;
        self.queued_exports.clear();
        if let Some(active) = &self.active
            && !self.cancel_requested
        {
            self.cancel_requested = true;
            return vec![QueueAction::Cancel { job_id: active.id }];
        }
        Vec::new()
    }

    fn advance(&mut self) -> Vec<QueueAction> {
        if self.active.is_some() {
            return Vec::new();
        }
        if let Some(job) = self.queued_exports.pop_front() {
            self.active = Some(job.clone());
            self.cancel_requested = false;
            return vec![QueueAction::Start(job)];
        }
        if let Some(spec) = self.pending_preview.take() {
            self.next_id += 1;
            let job = QueueJob {
                id: self.next_id,
                kind: RenderKind::Preview,
                spec,
            };
            self.active = Some(job.clone());
            self.cancel_requested = false;
            return vec![QueueAction::Start(job)];
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export_spec(name: &str) -> RenderJobSpec {
        RenderJobSpec {
            project_id: "p1".into(),
            cache_key: format!("export-{name}"),
            payload: name.into(),
        }
    }

    #[test]
    fn rapid_preview_requests_coalesce_and_cancel_stale() {
        let mut queue = RenderQueue::new();
        let actions = queue.request_preview("p1", "key1");
        assert_eq!(actions.len(), 1);
        let QueueAction::Start(first) = &actions[0] else {
            panic!("expected start");
        };
        let first_id = first.id;

        // Same key is a no-op.
        assert!(queue.request_preview("p1", "key1").is_empty());

        // New change cancels active and keeps the latest pending only.
        let actions = queue.request_preview("p1", "key2");
        assert_eq!(actions, vec![QueueAction::Cancel { job_id: first_id }]);
        assert!(queue.request_preview("p1", "key3").is_empty());
        assert_eq!(
            queue.pending_preview().map(|s| s.cache_key.as_str()),
            Some("key3")
        );

        let actions = queue.on_cancelled(first_id);
        assert_eq!(actions.len(), 1);
        let QueueAction::Start(next) = &actions[0] else {
            panic!("expected next start");
        };
        assert_eq!(next.spec.cache_key, "key3");
        assert_eq!(next.kind, RenderKind::Preview);
    }

    #[test]
    fn export_preempts_preview_and_resumes_latest_preview() {
        let mut queue = RenderQueue::new();
        let QueueAction::Start(preview) = queue.request_preview("p1", "k1")[0].clone() else {
            panic!("expected preview start");
        };
        // Export request cancels preview.
        let actions = queue.request_export(export_spec("one"));
        assert_eq!(actions, vec![QueueAction::Cancel { job_id: preview.id }]);
        // A newer edit while cancelling replaces pending preview.
        assert!(queue.request_preview("p1", "k2").is_empty());
        let QueueAction::Start(export) = queue.on_cancelled(preview.id)[0].clone() else {
            panic!("expected export start after cancel");
        };
        assert_eq!(export.kind, RenderKind::Export);
        assert_eq!(export.spec.payload, "one");

        // Another export queues behind the active export.
        assert!(queue.request_export(export_spec("two")).is_empty());
        assert_eq!(queue.queued_export_count(), 1);

        // Completing the export starts the next export before the pending preview.
        let QueueAction::Start(second_export) = queue.on_finished(export.id)[0].clone() else {
            panic!("expected second export");
        };
        assert_eq!(second_export.spec.payload, "two");
        let QueueAction::Start(preview_again) = queue.on_finished(second_export.id)[0].clone()
        else {
            panic!("expected latest preview");
        };
        assert_eq!(preview_again.spec.cache_key, "k2");
        assert!(queue.on_finished(preview_again.id).is_empty());
        assert!(!queue.has_work());
    }

    #[test]
    fn cancel_export_removes_queued_and_cancels_active() {
        let mut queue = RenderQueue::new();
        let QueueAction::Start(active) = queue.request_export(export_spec("active"))[0].clone()
        else {
            panic!("expected start");
        };
        // Second export queues without starting.
        assert!(queue.request_export(export_spec("queued")).is_empty());
        // Cancel the queued one: active is untouched.
        let queued_id = queue.queued_exports.front().map(|job| job.id).unwrap_or(0);
        assert!(queue.cancel_export(queued_id).is_empty());
        assert_eq!(queue.queued_export_count(), 0);
        assert_eq!(queue.active().map(|job| job.id), Some(active.id));

        // Cancelling the active export emits a cancel action.
        assert_eq!(
            queue.cancel_export(active.id),
            vec![QueueAction::Cancel { job_id: active.id }]
        );
        assert!(queue.is_cancelling());
        assert!(queue.cancel_export(active.id).is_empty());
        assert!(queue.on_cancelled(active.id).is_empty());
        assert!(!queue.has_work());
    }

    #[test]
    fn clear_cancels_active_preview_and_drops_pending() {
        let mut queue = RenderQueue::new();
        let QueueAction::Start(active) = queue.request_preview("p1", "k1")[0].clone() else {
            panic!("expected start");
        };
        let actions = queue.request_preview("p1", "k2");
        assert_eq!(actions, vec![QueueAction::Cancel { job_id: active.id }]);
        // Active preview is already cancelling; clear only drops the pending preview.
        assert!(queue.clear().is_empty());
        assert!(queue.pending_preview().is_none());
        assert!(queue.is_cancelling());
        assert!(queue.on_cancelled(active.id).is_empty());
    }
}
