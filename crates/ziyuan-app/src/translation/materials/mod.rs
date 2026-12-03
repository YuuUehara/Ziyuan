//! Unapproved local material DTOs, pure validation and independent draft storage;
//! no production promotion.
mod bundle;
mod diff;
mod model;
mod preview;
mod store;
mod termbase;
mod validation;

pub use bundle::*;
pub use diff::*;
pub use model::*;
pub use termbase::{QuickMaterialInput, QuickMaterialReceipt, TermCandidate, TermProposalReport};
pub use validation::{MAX_MATERIAL_BYTES, check_material_editable, validate_material};
