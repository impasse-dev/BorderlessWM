//! Moves the windows at an edge that the user drags, all in one step from one thread.
//!
//! With a thread for each window, every app follows at its own speed, and what is behind the windows shows
//! between them or one covers the other. Here all of them wait for the slowest app, up to a point: one that takes
//! too long gets a thread of its own, so that it cannot hold up the others.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Dwm::DwmFlush;

use crate::mover::{Mover, To};
use crate::window::{self, Window};
use crate::zones::Rect;

/// how long the others wait for an app
const SLOW: u32 = 50;

#[derive(Default)]
struct State {
    next: Option<Vec<(Window, Rect)>>,
    busy: bool,
    closed: bool,
    steps: u32,
    took: Duration,
    longest: Duration,
    /// the ones that move on their own
    slow: Vec<Window>,
}

pub struct Together {
    shared: Arc<(Mutex<State>, Condvar)>,
    /// for the ones that are too slow
    movers: Arc<Movers>,
    started: Instant,
}

type Movers = Vec<(Window, Mover)>;

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Together {
    /// For these windows. The slow ones are known not to answer right now.
    pub fn new(movers: Movers, slow: Vec<Window>) -> Self {
        let state = State {
            slow,
            ..State::default()
        };
        let shared = Arc::new((Mutex::new(state), Condvar::new()));
        let movers = Arc::new(movers);
        let (own, others) = (Arc::clone(&shared), Arc::clone(&movers));
        thread::spawn(move || run(&own, &others));
        Self {
            shared,
            movers,
            started: Instant::now(),
        }
    }

    /// The places of all windows that moved since the start. They replace earlier ones that the windows have not
    /// got to yet.
    pub fn go(&self, places: Vec<(Window, Rect)>) {
        let (state, changed) = &*self.shared;
        lock(state).next = Some(places);
        changed.notify_all();
    }

    /// Waits until the windows are where they should be, but not longer than this.
    pub fn finish(&self, until: Instant) {
        let (state, changed) = &*self.shared;
        let working = |state: &mut State| state.next.is_some() || state.busy;
        let most = until.saturating_duration_since(Instant::now());
        let done = changed.wait_timeout_while(lock(state), most, working);
        let slow = done.unwrap_or_else(PoisonError::into_inner).0.slow.clone();
        for (_, mover) in self
            .movers
            .iter()
            .filter(|(window, _)| slow.contains(window))
        {
            mover.finish(until);
        }
    }

    /// How well the apps followed, for the log.
    pub fn about(&self) -> String {
        let state = lock(&self.shared.0);
        let time = self.started.elapsed().as_secs_f32().max(0.001);
        let ms = |time: Duration| time.as_secs_f32() * 1000.0;
        format!(
            "{} steps, {:.0} a second, {:.1} ms each, {:.1} ms at most, {} too slow for it",
            state.steps,
            state.steps as f32 / time,
            ms(state.took) / state.steps.max(1) as f32,
            ms(state.longest),
            state.slow.len()
        )
    }
}

impl Drop for Together {
    fn drop(&mut self) {
        let (state, changed) = &*self.shared;
        lock(state).closed = true;
        changed.notify_all();
    }
}

fn send(movers: &Movers, window: Window, place: Rect) {
    if let Some((_, mover)) = movers.iter().find(|(own, _)| *own == window) {
        mover.go(To::Place(place));
    }
}

fn run((state, changed): &(Mutex<State>, Condvar), movers: &Movers) {
    // where each of them was sent last
    let mut last: Vec<(Window, Rect)> = Vec::new();
    loop {
        let waiting = |state: &mut State| state.next.is_none() && !state.closed;
        let mut now = changed
            .wait_while(lock(state), waiting)
            .unwrap_or_else(PoisonError::into_inner);
        if now.closed {
            return;
        }
        now.busy = true;
        let mut places = now.next.take().unwrap_or_default();
        places.retain(|place| !last.contains(place));
        for (window, place) in &places {
            last.retain(|(known, _)| known != window);
            last.push((*window, *place));
            if now.slow.contains(window) {
                send(movers, *window, *place);
            }
        }
        places.retain(|(window, _)| !now.slow.contains(window));
        drop(now);
        let started = Instant::now();
        let sized = window::move_at_once(&places);
        // An app answers when it is done with that. The first answer can come from just before it.
        for (window, place) in places {
            if !(window.answers(SLOW) && window.answers(SLOW)) {
                lock(state).slow.push(window);
                send(movers, window, place);
            } else if sized.contains(&window) {
                window.cut();
            }
        }
        let took = started.elapsed();
        let mut now = lock(state);
        now.busy = false;
        now.steps += 1;
        now.took += took;
        now.longest = now.longest.max(took);
        changed.notify_all();
        drop(now);
        // more than once for each picture on the screen would be for nothing
        let _ = unsafe { DwmFlush() };
    }
}
