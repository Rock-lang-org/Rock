use crate::ids::{DefId, FieldId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MirFieldIdentity {
    pub owner: DefId,
    pub field_id: FieldId,
}

impl MirFieldIdentity {
    pub fn new(owner: DefId, field_id: FieldId) -> Self {
        Self { owner, field_id }
    }
}
