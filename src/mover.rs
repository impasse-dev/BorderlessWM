//! Everything that waits for another app, on a thread for each window.
//!
//! Windows waits for the other app while it moves one of its windows, takes its border off or shows it
//! again. An app that hangs would hold up everything else here, so only the thread of its own window waits.
//! What is to happen to one window happens in the order in which it was asked for.
//!
//! While the mouse moves faster than an app can follow, the places in between are left out.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::window::Window;
use crate::zones::Rect;

/// to the main window: something is done that it did not wait for, with the window in lparam
pub const ANSWERED: u32 = WM_APP + 53;

/// How long the main thread waits for an app, once until that goes on. Nearly all are done in a few
/// milliseconds, and then everything goes on as if there were no other thread.
const PATIENCE: Duration = Duration::from_millis(50);
/// A thread without anything to do ends after this time.
const IDLE: Duration = Duration::from_secs(10);
/// longer than any picture shows
const PICTURE: Duration = Duration::from_millis(20);

#[derive(Clone, Copy, PartialEq)]
pub enum To {
    Place(Rect),
    /// The left and top. The size stays as it is.
    Corner(i32, i32),
    /// Its border goes at the same time. Also says if its outline is black, should it keep its frame.
    Borderless(Rect, bool),
}

/// What came of something that was done to a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Done {
    Nothing,
    /// its border went, with its place after that, or stayed
    Stripped(Option<Rect>),
    /// Windows shows that its border is gone
    Bare,
    /// it has its border again, with its place if it is not maximized
    Restored(Option<Rect>),
    /// if its app had put the border back
    Back(bool),
    /// if it got its frame back, because it leaves room for that
    Framed(bool),
    /// its smallest width and height
    Least((i32, i32)),
}

type Job = Box<dyn FnOnce() -> Done + Send>;

enum What {
    Move(To, Arc<Mutex<Stats>>),
    Do(Job),
}

struct Task {
    owner: u64,
    what: What,
}

#[derive(Default)]
struct State {
    tasks: VecDeque<Task>,
    /// whose task it does now, and since when
    now: Option<(u64, Instant)>,
    /// the main thread has waited long enough for it, until there is nothing left to do
    is_late: bool,
    /// the one that the main thread waits for
    awaited: Option<u64>,
    done: Option<Done>,
    /// that the main thread did not wait for
    later: Vec<Done>,
    /// there is a thread
    runs: bool,
    /// for the next task
    count: u64,
}

impl State {
    fn is_busy(&self) -> bool {
        self.now.is_some() || !self.tasks.is_empty()
    }

    fn is_late(&self) -> bool {
        self.is_late || self.now.is_some_and(|now| now.1.elapsed() >= PATIENCE)
    }

    fn has(&self, owner: u64) -> bool {
        self.now.is_some_and(|now| now.0 == owner)
            || self.tasks.iter().any(|task| task.owner == owner)
    }

    fn next_owner(&mut self) -> u64 {
        self.count += 1;
        self.count
    }
}

struct Hand {
    window: Window,
    /// of the app: its other windows wait for the same one
    thread: u32,
    main: isize,
    state: Mutex<State>,
    changed: Condvar,
}

fn lock<T>(state: &Mutex<T>) -> MutexGuard<'_, T> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Hand {
    fn start(self: &Arc<Self>, state: &mut State) {
        if !state.runs {
            state.runs = true;
            let own = Arc::clone(self);
            thread::spawn(move || own.work());
        }
        self.changed.notify_all();
    }

    fn wait<'a>(
        &self,
        state: MutexGuard<'a, State>,
        most: Duration,
        is_working: impl FnMut(&mut State) -> bool,
    ) -> MutexGuard<'a, State> {
        let waited = self.changed.wait_timeout_while(state, most, is_working);
        waited.unwrap_or_else(PoisonError::into_inner).0
    }

    fn work(&self) {
        let mut moved: Option<Instant> = None;
        loop {
            let mut state = self.wait(lock(&self.state), IDLE, |state| state.tasks.is_empty());
            let Some(next) = state.tasks.front() else {
                state.runs = false;
                return;
            };
            let is_move = matches!(next.what, What::Move(..));
            if is_move && moved.take().is_some_and(|at| at.elapsed() < PICTURE) {
                // more than once for each picture on the screen would be for nothing
                drop(state);
                let _ = unsafe { DwmFlush() };
                continue;
            }
            let Some(task) = state.tasks.pop_front() else {
                continue;
            };
            let started = Instant::now();
            state.now = Some((task.owner, started));
            drop(state);
            let done = match task.what {
                What::Move(to, stats) => {
                    self.go(to);
                    moved = Some(Instant::now());
                    let is_left = lock(&stats).add(started.elapsed());
                    // else its mover tells
                    (is_left && matches!(to, To::Borderless(..))).then_some(Done::Bare)
                }
                What::Do(job) => Some(job()),
            };
            let mut state = lock(&self.state);
            state.now = None;
            if state.tasks.is_empty() {
                state.is_late = false;
            }
            if state.awaited == Some(task.owner) {
                state.awaited = None;
                state.done = done;
            } else if let Some(done) = done {
                state.later.push(done);
                let main = HWND(self.main as *mut _);
                let window = LPARAM(self.window.0);
                let _ = unsafe { PostMessageW(Some(main), ANSWERED, WPARAM(0), window) };
            }
            drop(state);
            self.changed.notify_all();
        }
    }

    fn go(&self, to: To) {
        let window = self.window;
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
    }
}

/// The threads of all windows.
pub struct Movers {
    main: isize,
    hands: HashMap<Window, Arc<Hand>>,
}

impl Movers {
    pub fn new(main: HWND) -> Self {
        Self {
            main: main.0 as isize,
            hands: HashMap::new(),
        }
    }

    fn hand(&mut self, window: Window) -> &Arc<Hand> {
        let main = self.main;
        self.hands.entry(window).or_insert_with(|| {
            Arc::new(Hand {
                window,
                thread: window.thread(),
                main,
                state: Mutex::default(),
                changed: Condvar::new(),
            })
        })
    }

    /// For one or more moves, of which only the last one counts.
    pub fn mover(&mut self, window: Window) -> Mover {
        let hand = Arc::clone(self.hand(window));
        let id = lock(&hand.state).next_owner();
        Mover {
            hand,
            id,
            stats: Arc::default(),
            started: Instant::now(),
        }
    }

    /// Does this after everything else that is to happen to the window, and waits for it. None if its app does
    /// not go on: then this comes later, with a message.
    pub fn run(
        &mut self,
        window: Window,
        job: impl FnOnce() -> Done + Send + 'static,
    ) -> Option<Done> {
        let is_late = self.is_late(window);
        let hand = self.hand(window);
        let mut state = lock(&hand.state);
        let owner = state.next_owner();
        let what = What::Do(Box::new(job));
        state.tasks.push_back(Task { owner, what });
        hand.start(&mut state);
        if is_late {
            state.is_late = true;
            return None;
        }
        state.awaited = Some(owner);
        let mut state = hand.wait(state, PATIENCE, |state| state.awaited.is_some());
        if state.awaited.take().is_some() {
            state.is_late = true;
            return None;
        }
        state.done.take()
    }

    /// The same, for something that nobody waits for.
    pub fn run_later(&mut self, window: Window, job: impl FnOnce() -> Done + Send + 'static) {
        let hand = self.hand(window);
        let mut state = lock(&hand.state);
        let owner = state.next_owner();
        let what = What::Do(Box::new(job));
        state.tasks.push_back(Task { owner, what });
        state.is_late = true;
        hand.start(&mut state);
    }

    /// If something is still to happen to the window.
    pub fn is_busy(&self, window: Window) -> bool {
        let hand = self.hands.get(&window);
        hand.is_some_and(|hand| lock(&hand.state).is_busy())
    }

    /// If its app is known to do nothing now, also from another one of its windows.
    pub fn is_late(&self, window: Window) -> bool {
        let thread = window.thread();
        let mut hands = self.hands.values();
        hands.any(|hand| hand.thread == thread && lock(&hand.state).is_late())
    }

    /// Waits a moment until everything has happened to the window. Gives if it has.
    pub fn wait(&self, window: Window) -> bool {
        let Some(hand) = self.hands.get(&window) else {
            return true;
        };
        let mut state = lock(&hand.state);
        if !state.is_late() {
            state = hand.wait(state, PATIENCE, |state| state.is_busy());
        }
        state.is_late |= state.is_busy();
        !state.is_busy()
    }

    /// What was done to the window while nobody waited for it.
    pub fn take_done(&self, window: Window) -> Vec<Done> {
        let hand = self.hands.get(&window);
        hand.map_or(Vec::new(), |hand| {
            std::mem::take(&mut lock(&hand.state).later)
        })
    }

    pub fn forget_closed(&mut self) {
        self.hands.retain(|window, _| window.exists());
    }

    /// Nothing more happens to any window, but for what has begun.
    pub fn stop(&mut self) {
        for hand in self.hands.values() {
            lock(&hand.state).tasks.clear();
        }
    }
}

/// How well the app followed.
#[derive(Default)]
struct Stats {
    last: Option<To>,
    moves: u32,
    took: Duration,
    longest: Duration,
    /// nobody waits for it anymore
    is_left: bool,
}

impl Stats {
    /// Gives if nobody waits for it.
    fn add(&mut self, took: Duration) -> bool {
        self.moves += 1;
        self.took += took;
        self.longest = self.longest.max(took);
        self.is_left
    }
}

pub struct Mover {
    hand: Arc<Hand>,
    id: u64,
    stats: Arc<Mutex<Stats>>,
    started: Instant,
}

impl Mover {
    /// Takes the place of an earlier one that the window has not got to yet.
    pub fn go(&self, to: To) {
        let mut stats = lock(&self.stats);
        if stats.last.replace(to) == Some(to) {
            return;
        }
        drop(stats);
        let mut state = lock(&self.hand.state);
        let mut tasks = state.tasks.iter_mut();
        let waiting = tasks.find(|task| task.owner == self.id);
        let what = What::Move(to, Arc::clone(&self.stats));
        if let Some(waiting) = waiting {
            waiting.what = what;
        } else {
            let owner = self.id;
            state.tasks.push_back(Task { owner, what });
        }
        self.hand.start(&mut state);
    }

    pub fn is_idle(&self) -> bool {
        !lock(&self.hand.state).has(self.id)
    }

    /// Waits until the window is where it should be, but not longer than this. It still goes there after that.
    pub fn finish(&self, until: Instant) {
        let mut state = lock(&self.hand.state);
        if !state.is_late() {
            let most = until.saturating_duration_since(Instant::now());
            state = self.hand.wait(state, most, |state| state.has(self.id));
        }
        let mut tasks = state.tasks.iter_mut();
        if let Some(task) = tasks.find(|task| task.owner == self.id) {
            // so that it is not taken back
            task.owner = 0;
        }
    }

    /// For the log.
    pub fn about(&self) -> String {
        let stats = lock(&self.stats);
        let time = self.started.elapsed().as_secs_f32().max(0.001);
        let ms = |time: Duration| time.as_secs_f32() * 1000.0;
        format!(
            "{} moves, {:.0} a second, {:.1} ms each, {:.1} ms at most",
            stats.moves,
            stats.moves as f32 / time,
            ms(stats.took) / stats.moves.max(1) as f32,
            ms(stats.longest)
        )
    }
}

impl Drop for Mover {
    fn drop(&mut self) {
        lock(&self.stats).is_left = true;
        // the border has to go also if the window goes somewhere else by now
        let is_needed = |what: &What| matches!(what, What::Move(To::Borderless(..), _));
        let mut state = lock(&self.hand.state);
        let id = self.id;
        state
            .tasks
            .retain(|task| task.owner != id || is_needed(&task.what));
        if state.tasks.is_empty() && state.now.is_none() {
            state.is_late = false;
        }
        drop(state);
        self.hand.changed.notify_all();
    }
}
