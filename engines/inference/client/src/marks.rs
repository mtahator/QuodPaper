//! Where the text of a call may go (plan 2026-12-12 C3): each command that sends paper text to a
//! model marks its call with the papers it reads; every model request of that call takes the mark.
//! A call that was not marked, or whose mark could not be decided, stays on this computer.

use std::collections::HashMap;
use std::sync::Arc;

use ep_bus::Cx;
use ep_inference_contract::Sensitivity;
use parking_lot::Mutex;

type ByCall = Arc<Mutex<HashMap<u128, Reach>>>;

/// How far the text of a call may go, and whose it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    /// How far it may go.
    pub sensitivity: Sensitivity,
    /// The papers it is from (ids): what a service uses is counted for them.
    pub papers: Vec<String>,
}

impl From<Sensitivity> for Reach {
    fn from(sensitivity: Sensitivity) -> Self {
        Self {
            sensitivity,
            papers: Vec::new(),
        }
    }
}

/// Marks by call.
#[derive(Clone, Default, Debug)]
pub(crate) struct Marks(ByCall);

/// The model of the chat, by call: apart from the marks, which end with a part of the call.
#[derive(Clone, Default, Debug)]
pub(crate) struct Voices(Arc<Mutex<HashMap<u128, String>>>);

/// The model of one call of the chat; forgotten when the call ends.
#[derive(Debug)]
pub struct Voice {
    voices: Voices,
    id: u128,
    /// The model, written as in `Models.chat`; none when nobody could say.
    pub model: Option<String>,
}

impl Drop for Voice {
    fn drop(&mut self) {
        self.voices.0.lock().remove(&self.id);
    }
}

impl Voices {
    pub(crate) fn set(&self, cx: &Cx, model: Option<String>) -> Voice {
        let id = cx.correlation.as_u128();
        if let Some(m) = &model {
            self.0.lock().insert(id, m.clone());
        }
        Voice {
            voices: self.clone(),
            id,
            model,
        }
    }

    pub(crate) fn of(&self, cx: &Cx) -> Option<String> {
        self.0.lock().get(&cx.correlation.as_u128()).cloned()
    }
}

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
    pub(crate) fn set(&self, cx: &Cx, s: Reach) -> Marked {
        let id = cx.correlation.as_u128();
        self.0.lock().insert(id, s);
        Marked {
            marks: self.0.clone(),
            id,
        }
    }

    pub(crate) fn of(&self, cx: &Cx) -> Reach {
        self.0
            .lock()
            .get(&cx.correlation.as_u128())
            .cloned()
            .unwrap_or(Sensitivity::LocalOnly.into())
    }
}
