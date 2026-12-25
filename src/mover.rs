//! Moves a window from a thread of its own.
//!
//! Windows waits for the other app while it moves one of its windows. A slow app would hold up
//! everything else here, so only its own thread waits. While the mouse moves faster than the app
//! can follow, the places in between are left out.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Dwm::DwmFlush;

use crate::window::Window;
use crate::zones::Rect;

#[derive(Clone, Copy, PartialEq)]
pub enum To {
    Place(Rect),
    /// The left and top. The size stays as it is.
    Corner(i32, i32),
    /// Its border goes at the same time. Also says if its outline is black, should it keep its frame.
    Borderless(Rect, bool),
}

#[derive(Default)]
struct State {
    next: Option<To>,
    last: Option<To>,
    busy: bool,
    closed: bool,
    moves: u32,
    took: Duration,
    longest: Duration,
}

pub struct Mover {
    shared: Arc<(Mutex<State>, Condvar)>,
    started: Instant,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Mover {
    pub fn new(window: Window) -> Self {
        let shared = Arc::new((Mutex::new(State::default()), Condvar::new()));
        let own = Arc::clone(&shared);
        thread::spawn(move || run(window, &own));
        Self {
            shared,
            started: Instant::now(),
        }
    }

    /// Takes the place of an earlier one that the window has not got to yet.
    pub fn go(&self, to: To) {
        let (state, changed) = &*self.shared;
        let mut state = lock(state);
        if state.last != Some(to) {
            state.last = Some(to);
            state.next = Some(to);
            changed.notify_all();
        }
    }

    pub fn is_idle(&self) -> bool {
        let state = lock(&self.shared.0);
        state.next.is_none() && !state.busy
    }

    /// Waits until the window is where it should be, but not for an app that hangs.
    pub fn finish(&self) {
        let (state, changed) = &*self.shared;
        let working = |state: &mut State| state.next.is_some() || state.busy;
        let most = Duration::from_millis(300);
        drop(changed.wait_timeout_while(lock(state), most, working));
    }

    /// How well the app followed, for the log.
    pub fn about(&self) -> String {
        let state = lock(&self.shared.0);
        let time = self.started.elapsed().as_secs_f32().max(0.001);
        let ms = |time: Duration| time.as_secs_f32() * 1000.0;
        format!(
            "{} moves, {:.0} a second, {:.1} ms each, {:.1} ms at most",
            state.moves,
            state.moves as f32 / time,
            ms(state.took) / state.moves.max(1) as f32,
            ms(state.longest)
        )
    }
}

impl Drop for Mover {
    fn drop(&mut self) {
        let (state, changed) = &*self.shared;
        lock(state).closed = true;
        changed.notify_all();
    }
}

fn run(window: Window, (state, changed): &(Mutex<State>, Condvar)) {
    loop {
        let waiting = |state: &mut State| state.next.is_none() && !state.closed;
        let mut now = changed
            .wait_while(lock(state), waiting)
            .unwrap_or_else(PoisonError::into_inner);
        // the border has to go also if the window goes somewhere else by now
        let is_needed = |to: &To| matches!(to, To::Borderless(..));
        if now.closed && !now.next.as_ref().is_some_and(is_needed) {
            return;
        }
        let Some(to) = now.next.take() else {
            continue;
        };
        now.busy = true;
        drop(now);
        let started = Instant::now();
        match to {
            To::Place(place) => {
                window.move_to(place);
            }
            To::Corner(left, top) => {
                let place = window.place();
                window.move_to(place.offset(left - place.left, top - place.top));
            }
            To::Borderless(place, black_outline) => window.show_borderless(place, black_outline),
        }
        let took = started.elapsed();
        let mut now = lock(state);
        now.busy = false;
        now.moves += 1;
        now.took += took;
        now.longest = now.longest.max(took);
        changed.notify_all();
        let closed = now.closed;
        drop(now);
        if !closed {
            // more than once for each picture on the screen would be for nothing
            let _ = unsafe { DwmFlush() };
        }
    }
}
