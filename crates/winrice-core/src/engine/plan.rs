//! Plans: the difference between the current state and a target snapshot,
//! as ordered, typed steps (spec 003 §2 and §4).

use super::hash::Hash;
use super::resource::{KeyKind, ResourceKey, ResourceState};
use std::collections::BTreeMap;
use std::fmt;

/// A full snapshot: the state of every managed resource. A key that isn't in
/// the snapshot is not managed and is never touched.
pub type Snapshot = BTreeMap<ResourceKey, ResourceState>;

/// One operation on one resource (spec 003 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StepKind {
    CreateDir,
    RemoveDir,
    WriteFile,
    DeleteFile,
    CreateRegKey,
    DeleteRegKey,
    SetRegValue,
    DeleteRegValue,
}

impl StepKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::CreateDir => "create_dir",
            Self::RemoveDir => "remove_dir",
            Self::WriteFile => "write_file",
            Self::DeleteFile => "delete_file",
            Self::CreateRegKey => "create_reg_key",
            Self::DeleteRegKey => "delete_reg_key",
            Self::SetRegValue => "set_reg_value",
            Self::DeleteRegValue => "delete_reg_value",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        [
            Self::CreateDir,
            Self::RemoveDir,
            Self::WriteFile,
            Self::DeleteFile,
            Self::CreateRegKey,
            Self::DeleteRegKey,
            Self::SetRegValue,
            Self::DeleteRegValue,
        ]
        .into_iter()
        .find(|k| k.name() == s)
    }

    fn is_removal(self) -> bool {
        matches!(
            self,
            Self::RemoveDir | Self::DeleteFile | Self::DeleteRegKey | Self::DeleteRegValue
        )
    }
}

/// A step: `key` goes from `before` to `after`. It runs only if the resource
/// is still `before` (compare-and-swap); its inverse only if it is `after`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub kind: StepKind,
    pub key: ResourceKey,
    pub before: ResourceState,
    pub after: ResourceState,
}

impl Step {
    /// The step that takes `key` from `before` to `after`, or `None` when they
    /// are equal. Fails when a state doesn't fit the key's kind.
    pub fn between(
        key: &ResourceKey,
        before: &ResourceState,
        after: &ResourceState,
    ) -> Result<Option<Self>, PlanError> {
        for s in [before, after] {
            if !key.accepts(s) {
                return Err(PlanError::StateMismatch {
                    key: key.to_string(),
                    state: s.to_db(),
                });
            }
        }
        if before == after {
            return Ok(None);
        }
        let removing = *after == ResourceState::Absent;
        let kind = match (key.kind(), removing) {
            (KeyKind::Dir, false) => StepKind::CreateDir,
            (KeyKind::Dir, true) => StepKind::RemoveDir,
            (KeyKind::File, false) => StepKind::WriteFile,
            (KeyKind::File, true) => StepKind::DeleteFile,
            (KeyKind::RegKey, false) => StepKind::CreateRegKey,
            (KeyKind::RegKey, true) => StepKind::DeleteRegKey,
            (KeyKind::RegValue, false) => StepKind::SetRegValue,
            (KeyKind::RegValue, true) => StepKind::DeleteRegValue,
        };
        Ok(Some(Self {
            kind,
            key: key.clone(),
            before: before.clone(),
            after: after.clone(),
        }))
    }

    /// The step that undoes this one.
    pub fn inverse(&self) -> Self {
        let kind = match self.kind {
            StepKind::CreateDir => StepKind::RemoveDir,
            StepKind::RemoveDir => StepKind::CreateDir,
            StepKind::DeleteFile => StepKind::WriteFile,
            StepKind::WriteFile if self.before == ResourceState::Absent => StepKind::DeleteFile,
            StepKind::WriteFile => StepKind::WriteFile,
            StepKind::CreateRegKey => StepKind::DeleteRegKey,
            StepKind::DeleteRegKey => StepKind::CreateRegKey,
            StepKind::DeleteRegValue => StepKind::SetRegValue,
            StepKind::SetRegValue if self.before == ResourceState::Absent => {
                StepKind::DeleteRegValue
            }
            StepKind::SetRegValue => StepKind::SetRegValue,
        };
        Self {
            kind,
            key: self.key.clone(),
            before: self.after.clone(),
            after: self.before.clone(),
        }
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} {} -> {}",
            self.kind.name(),
            self.key,
            self.before.to_db(),
            self.after.to_db()
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error("{key} can't be in state {state}")]
    StateMismatch { key: String, state: String },
    /// The target creates something whose parent the target removes or
    /// doesn't have.
    #[error("{key} needs its parent {parent}, which the target doesn't keep")]
    MissingParent { key: String, parent: String },
}

/// An ordered list of steps and its hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<Step>,
    /// SHA-256 of the canonical step list. The apply request must carry the
    /// same hash, so what runs is exactly what was shown (ADR 0007).
    pub hash: Hash,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

/// Builds the plan from `current` (what is on the system now, for every key
/// of the target) to `target`.
///
/// Order (spec 003 §4), computed here and never taken from a pack:
/// 1. writes: folders and registry keys parent-first, then files, then
///    registry values (a value may point to a file);
/// 2. removals, after all writes: registry values, files, then registry keys
///    and folders child-first.
pub fn build(current: &Snapshot, target: &Snapshot) -> Result<Plan, PlanError> {
    check_parents(target)?;
    let mut steps = Vec::new();
    for (key, after) in target {
        let before = current.get(key).unwrap_or(&ResourceState::Absent);
        if let Some(step) = Step::between(key, before, after)? {
            steps.push(step);
        }
    }
    steps.sort_by_cached_key(order);
    let hash = hash_steps(&steps);
    Ok(Plan { steps, hash })
}

/// Sort key: (phase, group, depth, key). Depth counts up for creations and
/// down for removals.
fn order(step: &Step) -> (u8, u8, i64, ResourceKey) {
    let depth = step.key.depth() as i64;
    let (phase, group, depth) = match step.kind {
        StepKind::CreateDir => (0, 0, depth),
        StepKind::CreateRegKey => (0, 1, depth),
        StepKind::WriteFile => (0, 2, depth),
        StepKind::SetRegValue => (0, 3, depth),
        StepKind::DeleteRegValue => (1, 0, -depth),
        StepKind::DeleteFile => (1, 1, -depth),
        StepKind::DeleteRegKey => (1, 2, -depth),
        StepKind::RemoveDir => (1, 3, -depth),
    };
    debug_assert_eq!(phase == 1, step.kind.is_removal());
    (phase, group, depth, step.key.clone())
}

/// A target may only put something in a folder or registry key that the
/// target also keeps (or that isn't managed at all, like the user's own
/// folders above the managed ones).
fn check_parents(target: &Snapshot) -> Result<(), PlanError> {
    for (key, state) in target {
        if *state == ResourceState::Absent {
            continue;
        }
        let parent = match key.kind() {
            KeyKind::Dir | KeyKind::File => {
                key.path().and_then(|p| p.parent()).map(ResourceKey::dir)
            }
            KeyKind::RegKey => key
                .hkcu_key()
                .and_then(|k| k.parent())
                .map(ResourceKey::reg_key),
            KeyKind::RegValue => key.hkcu_key().cloned().map(ResourceKey::reg_key),
        };
        if let Some(parent) = parent
            && target.get(&parent) == Some(&ResourceState::Absent)
        {
            return Err(PlanError::MissingParent {
                key: key.to_string(),
                parent: parent.to_string(),
            });
        }
    }
    Ok(())
}

fn hash_steps(steps: &[Step]) -> Hash {
    let mut text = String::from("winrice-plan-v1\n");
    for (i, s) in steps.iter().enumerate() {
        text.push_str(&format!("{i} {s}\n"));
    }
    Hash::of(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::{RegKind, RegValue};

    fn k(s: &str) -> ResourceKey {
        ResourceKey::parse(s).expect(s)
    }

    fn file(data: &[u8]) -> ResourceState {
        ResourceState::File {
            hash: Hash::of(data),
            size: data.len() as u64,
        }
    }

    fn sz(s: &str) -> ResourceState {
        ResourceState::RegValue(RegValue {
            kind: RegKind::Sz,
            data: s.bytes().collect(),
        })
    }

    #[test]
    fn equal_snapshots_give_an_empty_plan() {
        let s: Snapshot = [(k(r"file:{Profile}\a"), file(b"x"))].into();
        let plan = build(&s, &s).expect("plan");
        assert!(plan.is_empty());
    }

    #[test]
    fn order_writes_then_removals() {
        let current: Snapshot = [
            (k(r"file:{Profile}\old\f"), file(b"o")),
            (k(r"dir:{Profile}\old"), ResourceState::Dir),
            (k(r"regval:HKCU\Software\T|Old"), sz("o")),
        ]
        .into();
        let target: Snapshot = [
            (k(r"file:{Profile}\old\f"), ResourceState::Absent),
            (k(r"dir:{Profile}\old"), ResourceState::Absent),
            (k(r"regval:HKCU\Software\T|Old"), ResourceState::Absent),
            (k(r"dir:{Profile}\new"), ResourceState::Dir),
            (k(r"dir:{Profile}\new\deep"), ResourceState::Dir),
            (k(r"file:{Profile}\new\deep\f"), file(b"n")),
            (k(r"regkey:HKCU\Software\T\K"), ResourceState::RegKey),
            (k(r"regval:HKCU\Software\T\K|Run"), sz("f")),
        ]
        .into();
        let plan = build(&current, &target).expect("plan");
        let kinds: Vec<_> = plan.steps.iter().map(|s| s.kind).collect();
        use StepKind::*;
        assert_eq!(
            kinds,
            [
                CreateDir,
                CreateDir,
                CreateRegKey,
                WriteFile,
                SetRegValue,
                DeleteRegValue,
                DeleteFile,
                RemoveDir
            ]
        );
        assert_eq!(plan.steps[0].key, k(r"dir:{Profile}\new"), "parent first");
        assert_eq!(plan.steps[1].key, k(r"dir:{Profile}\new\deep"));
    }

    #[test]
    fn nested_removals_are_child_first() {
        let current: Snapshot = [
            (k(r"dir:{Profile}\a"), ResourceState::Dir),
            (k(r"dir:{Profile}\a\b"), ResourceState::Dir),
            (k(r"regkey:HKCU\Software\T"), ResourceState::RegKey),
            (k(r"regkey:HKCU\Software\T\U"), ResourceState::RegKey),
        ]
        .into();
        let target: Snapshot = current
            .keys()
            .map(|key| (key.clone(), ResourceState::Absent))
            .collect();
        let plan = build(&current, &target).expect("plan");
        let keys: Vec<_> = plan.steps.iter().map(|s| s.key.to_string()).collect();
        assert_eq!(
            keys,
            [
                r"regkey:HKCU\Software\T\U",
                r"regkey:HKCU\Software\T",
                r"dir:{Profile}\a\b",
                r"dir:{Profile}\a",
            ]
        );
    }

    #[test]
    fn missing_keys_count_as_absent_and_unlisted_keys_are_untouched() {
        let current: Snapshot = [(k(r"file:{Profile}\user-owned"), file(b"u"))].into();
        let target: Snapshot = [(k(r"file:{Profile}\new"), file(b"n"))].into();
        let plan = build(&current, &target).expect("plan");
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.steps[0].before, ResourceState::Absent);
    }

    #[test]
    fn mismatched_states_and_missing_parents_are_refused() {
        let target: Snapshot = [(k(r"file:{Profile}\a"), ResourceState::Dir)].into();
        assert!(matches!(
            build(&Snapshot::new(), &target),
            Err(PlanError::StateMismatch { .. })
        ));
        let target: Snapshot = [
            (k(r"dir:{Profile}\d"), ResourceState::Absent),
            (k(r"file:{Profile}\d\f"), file(b"x")),
        ]
        .into();
        assert!(matches!(
            build(&Snapshot::new(), &target),
            Err(PlanError::MissingParent { .. })
        ));
    }

    #[test]
    fn inverse_undoes_and_hash_tracks_content() {
        let key = k(r"file:{Profile}\a");
        let new = Step::between(&key, &ResourceState::Absent, &file(b"x"))
            .expect("ok")
            .expect("step");
        assert_eq!(new.inverse().kind, StepKind::DeleteFile);
        assert_eq!(new.inverse().inverse(), new);
        let change = Step::between(&key, &file(b"x"), &file(b"y"))
            .expect("ok")
            .expect("step");
        assert_eq!(change.inverse().kind, StepKind::WriteFile);
        assert_eq!(change.inverse().after, file(b"x"));

        let t1: Snapshot = [(key.clone(), file(b"x"))].into();
        let t2: Snapshot = [(key.clone(), file(b"y"))].into();
        let empty = Snapshot::new();
        let h1 = build(&empty, &t1).expect("p").hash;
        assert_eq!(h1, build(&empty, &t1).expect("p").hash, "stable");
        assert_ne!(
            h1,
            build(&empty, &t2).expect("p").hash,
            "content changes it"
        );
    }

    #[test]
    fn inverse_of_changing_a_value_changes_it_back() {
        let s = Step {
            kind: StepKind::SetRegValue,
            key: k(r"regval:HKCU\Software\T|V"),
            before: sz("old"),
            after: sz("new"),
        };
        let inv = s.inverse();
        assert_eq!(inv.kind, StepKind::SetRegValue);
        assert_eq!(inv.after, sz("old"));
    }

    #[test]
    fn deletions_go_deepest_first() {
        let current: Snapshot = [
            (k(r"file:{Profile}\a\f"), file(b"1")),
            (k(r"file:{Profile}\a\b\g"), file(b"2")),
            (k(r"regval:HKCU\Software\T|V"), sz("1")),
            (k(r"regval:HKCU\Software\T\U|W"), sz("2")),
        ]
        .into();
        let target: Snapshot = current
            .keys()
            .map(|key| (key.clone(), ResourceState::Absent))
            .collect();
        let plan = build(&current, &target).expect("plan");
        let keys: Vec<String> = plan.steps.iter().map(|s| s.key.to_string()).collect();
        assert_eq!(
            keys,
            [
                r"regval:HKCU\Software\T\U|W",
                r"regval:HKCU\Software\T|V",
                r"file:{Profile}\a\b\g",
                r"file:{Profile}\a\f",
            ]
        );
    }
}
