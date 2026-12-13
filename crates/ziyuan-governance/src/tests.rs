use super::*;
use ziyuan_core::{
    Agent, AgentId, Capability, CensorVerdict, CourtEvent, DagNode, Department, Edict, Evidence,
    GovernanceMode, Office, Seal, TaskId, TokenUsage, TranslationKind, TranslationLink, Verdict,
};

const PROJECT: &str = "0123456789abcdef0123456789abcdef";
const BLOCK: &str = "c0001-b0001";

fn translation_link(kind: TranslationKind, output_path: &str) -> TranslationLink {
    TranslationLink {
        project: PROJECT.into(),
        block: BLOCK.into(),
        kind,
        source_hash: "a".repeat(64),
        context_version: 0,
        output_path: output_path.into(),
        zhupi_hash: if kind.writes() {
            "b".repeat(64)
        } else {
            String::new()
        },
    }
}

fn issue(court: &mut Court, department: Department, seal: Seal) -> TaskId {
    let edict = court.new_edict(department, "译书".into(), seal).unwrap();
    let id = edict.id;
    court
        .apply(&CourtEvent::EdictIssued(Box::new(edict)))
        .unwrap();
    id
}

fn translation_seal(write: bool) -> Seal {
    let mut capabilities: std::collections::BTreeSet<Capability> = [Capability::ReadFile].into();
    if write {
        capabilities.insert(Capability::WriteFile);
    }
    Seal {
        capabilities,
        scope: vec![format!("translations/{PROJECT}/{BLOCK}/")],
        mcp: Default::default(),
    }
}

mod dag_and_personnel;
mod modes_and_censor;
mod translation_events;
