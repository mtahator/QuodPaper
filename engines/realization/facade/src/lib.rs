//! The Realization engine's Phase 1 stub (P1.M7.BRG.2): `realization.from_selection` is on the bus
//! with its contract, and answers `not_available`. The Lab registers the real engine instead
//! (Phase 2, REA.F); the Reader does not register this stub, so it hides the menu item.

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Permission, RegisterError, Spec, Stability};
pub use ep_realization_contract as contract;
use ep_realization_contract::{FromSelection, RealizationPlan, commands as cmd, errors};

/// The stub engine.
#[derive(Debug, Default)]
pub struct RealizationStub;

impl RealizationStub {
    /// A new stub.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self)
    }

    /// Put `realization.from_selection` on the bus.
    ///
    /// # Errors
    /// The command is there already.
    pub fn register(self: &Arc<Self>, bus: &Arc<Bus>) -> Result<(), RegisterError> {
        bus.register(
            Spec {
                name: cmd::FROM_SELECTION,
                summary: "Make a realization plan (protocol, notebook, simulation, derivation) from a selected method; Phase 1 stub",
                stability: Stability::Experimental,
                permission: Permission::read(),
            },
            move |_cx, i: FromSelection| async move { from_selection(&i) },
        )
    }
}

fn from_selection(i: &FromSelection) -> Result<RealizationPlan, CommandError> {
    if i.text.trim().is_empty() {
        return Err(CommandError::failed(
            errors::EMPTY_SELECTION,
            "select a method first",
        ));
    }
    Err(CommandError::failed(
        errors::NOT_AVAILABLE,
        "making an experiment from a method comes with the Lab",
    ))
}
