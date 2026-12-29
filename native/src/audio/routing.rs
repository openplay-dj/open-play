use super::{devices::Device, *};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Route {
    pub device: Device,
    pub cue: bool,
}

pub(crate) struct Driver {
    pub discover: fn() -> Result<Vec<Device>, String>,
    pub open: fn(Option<&Route>) -> Result<Audio, String>,
}

impl Default for Driver {
    fn default() -> Self {
        Self {
            discover: devices::list,
            open: |route| match route {
                Some(r) => Audio::launch(true, r.cue, Some(&r.device)),
                None => Audio::with_cue(false, false),
            },
        }
    }
}

impl Audio {
    pub fn with_cue(audible: bool, cue_output: bool) -> Result<Self, String> {
        Self::launch(audible, cue_output, None)
    }

    fn launch(audible: bool, cue_output: bool, selected: Option<&Device>) -> Result<Self, String> {
        let engine = Arc::new(Mutex::new(Engine::default()));
        let status = Arc::new(Status::default());
        let (stream, output, route) = if audible {
            let (stream, output, device) = output::open(&status, cue_output, selected)?;
            (
                Some(stream),
                Some(output),
                Some(Route {
                    device,
                    cue: cue_output,
                }),
            )
        } else {
            (None, None, None)
        };
        let recording =
            crate::recording::Recorder::new(output.as_ref().map_or(48_000, |out| out.rate));
        let mixer = Arc::clone(&engine);
        let signals = Arc::clone(&status);
        let worker = thread::Builder::new()
            .name("open-play-mix".into())
            .spawn(move || mix(&mixer, &signals, output))
            .map_err(|e| format!("Cannot start mixer: {e}"))?;
        Ok(Self {
            previous: Default::default(),
            engine,
            status,
            worker: Some(worker),
            recording,
            record_input: Default::default(),
            stream,
            route,
        })
    }

    pub(crate) fn route(&self) -> Option<&Route> {
        self.route.as_ref()
    }

    pub(crate) fn replace(&mut self, mut next: Self) -> Result<(), String> {
        if self.recording.busy() {
            return Err("Finish recording before switching output.".into());
        }
        {
            // Each worker keeps its own mutex. Only move the paused engine
            // after the new stream has opened successfully on an empty mixer.
            let mut old = self.engine.lock().map_err(|_| "Mixer unavailable.")?;
            let mut fresh = next.engine.lock().map_err(|_| "New mixer unavailable.")?;
            if old.output_busy() || next.failed() {
                return Err(
                    "Output change interrupted. Check the device and stop all decks.".into(),
                );
            }
            old.reset_output();
            std::mem::swap(&mut *old, &mut *fresh);
        }
        next.record_input = self.record_input;
        next.recording.inherit_idle(&mut self.recording);
        *self = next;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn simulated(route: Option<&Route>) -> Result<Self, String> {
        let mut audio = Self::with_cue(false, false)?;
        audio.route = route.cloned();
        Ok(audio)
    }
    #[cfg(test)]
    pub(crate) fn simulate_loss(&self) {
        self.status.failed.store(true, Relaxed);
    }
}
