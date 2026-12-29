//! Verified rows copied to a durable stage before its namespace is selected.
use anyhow::{Context, Result};
use kasumi_store::{EncryptedTable, NamespaceStage, WriteOp};
use std::sync::Arc;

pub(crate) enum PreparedRows {
    Empty,
    Staged(Arc<EncryptedTable>),
}

impl PreparedRows {
    pub(crate) fn stage(&self, stage: &NamespaceStage) -> Result<()> {
        match self {
            Self::Empty => stage.seal_empty(),
            Self::Staged(table) => stage.write_table(table),
        }
    }
}

/// Prepared namespace activation. Rows reach a fresh namespace in bounded
/// batches before the coordinator publishes its catalog binding with the
/// checkpoint/applied cursor. An abandoned stage remains durably reclaimable.
pub(crate) struct Installation<View> {
    pub(crate) rows: Option<PreparedRows>,
    pub(crate) writes: Vec<WriteOp>,
    pub(crate) view: View,
    // Last: selection-write buffers retire before the stage's descriptor credit.
    pub(crate) staging: Option<NamespaceStage>,
}
impl<View> Installation<View> {
    pub(crate) fn stage(&self) -> Result<()> {
        if let Some(rows) = &self.rows {
            rows.stage(self.staging.as_ref().context("namespace stage absent")?)?;
        }
        Ok(())
    }
    pub(crate) fn writes(&self) -> &[WriteOp] {
        &self.writes
    }
}
