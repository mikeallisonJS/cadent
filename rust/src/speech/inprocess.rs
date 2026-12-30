//! The runtime in the caller's own address space, behind the same seam.
//!
//! Not what the resident process uses: it exists so the seam is exercised
//! without a worker, and for platforms where one process is the right
//! arrangement.

use super::runtime::Runtime;
use super::{Landed, ModelSpec, Rung, SpeechEngine};
use std::sync::Mutex;

pub struct InProcessEngine {
    spec: ModelSpec,
    state: Mutex<(Runtime, Option<Landed>)>,
}

impl InProcessEngine {
    pub fn new(spec: ModelSpec) -> Self {
        InProcessEngine {
            spec,
            state: Mutex::new((Runtime::default(), None)),
        }
    }

    fn ensure_loaded(&self, state: &mut (Runtime, Option<Landed>)) -> Result<(), String> {
        if state.1.is_some() {
            return Ok(());
        }
        let mut last = String::from("no rung to load on");
        for rung in &self.spec.ladder {
            let seconds: &[u32] = if *rung == Rung::Gpu { &[1, 4, 12] } else { &[1] };
            let attempt = state
                .0
                .load(&self.spec.path, *rung, self.spec.threads)
                .and_then(|landed| state.0.warm_up(seconds).map(|()| landed));
            match attempt {
                Ok(landed) => {
                    state.1 = Some(landed);
                    return Ok(());
                }
                Err(err) => last = err,
            }
        }
        state.0.close();
        Err(last)
    }
}

impl SpeechEngine for InProcessEngine {
    fn prepare(&self) {
        let mut state = self.state.lock().unwrap();
        if let Err(err) = self.ensure_loaded(&mut state) {
            crate::warn!("speech model did not load: {err}");
        }
    }

    fn transcribe(&self, pcm: &[f32], vocabulary: &[String]) -> Result<String, String> {
        let mut state = self.state.lock().unwrap();
        self.ensure_loaded(&mut state)?;
        state.0.run(pcm, vocabulary)
    }

    fn landed(&self) -> Option<Landed> {
        self.state.lock().unwrap().1.clone()
    }

    fn release(&self) {
        let mut state = self.state.lock().unwrap();
        state.0.close();
        state.1 = None;
    }
}
