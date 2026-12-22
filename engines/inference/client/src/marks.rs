//! Where the text of a call may go (plan 2026-12-12 C3): each command that sends paper text to a
//! model marks its call with the papers it reads; every model request of that call takes the mark.
//! A call that was not marked, or whose mark could not be decided, stays on this computer.

use std::collections::HashMap;
use std::sync::Arc;

use ep_bus::Cx;
use ep_inference_contract::Sensitivity;
use parking_lot::Mutex;

type ByCall = Arc<Mutex<HashMap<u128, Sensitivity>>>;

/// Marks by call.
#[derive(Clone, Default, Debug)]
pub(crate) struct Marks(ByCall);

/// The mark of one call; removed when the call ends.
#[derive(Debug)]
pub struct Marked {
    marks: ByCall,
    id: u128,
}

impl Drop for Marked {
    fn drop(&mut self) {
        self.marks.lock().remove(&self.id);
    }
}

impl Marks {
    pub(crate) fn set(&self, cx: &Cx, s: Sensitivity) -> Marked {
        let id = cx.correlation.as_u128();
        self.0.lock().insert(id, s);
        Marked {
            marks: self.0.clone(),
            id,
        }
    }

    pub(crate) fn of(&self, cx: &Cx) -> Sensitivity {
        self.0
            .lock()
            .get(&cx.correlation.as_u128())
            .copied()
            .unwrap_or(Sensitivity::LocalOnly)
    }
}
