//! The messages under the pointer hold still: their time stops, and what goes or comes does not move the others. A
//! button does not slip from under the pointer on its way to it, nor another one take its place.

use std::{cell::Cell, rc::Rc, time::Instant};

use gpui::{Bounds, Global, MouseExitEvent, MouseMoveEvent, canvas};

use super::*;

/// Where a message was last drawn.
pub(in crate::shell) type Place = Rc<Cell<Bounds<Pixels>>>;

/// How long a message still has.
pub(in crate::shell) struct Stay {
    left: Duration,
    /// When that time last began to run.
    since: Instant,
    /// Which timer counts: those set before a stop are over.
    run: usize,
}

/// The places held while the pointer is over the messages, from the top: a message that goes leaves its own empty.
/// There is one window, so one of these. Empty: nothing is held.
#[derive(Default)]
struct Held(Vec<Spot>);

impl Global for Held {}

/// The place of the message `id`, held.
struct Spot {
    id: usize,
    place: Place,
    /// What it says, if it is a failure: said again, it comes back there.
    failure: Option<String>,
}

impl Spot {
    fn of(toast: &Toast) -> Self {
        let failure = (toast.tone == Tone::Failed).then(|| toast.text.clone());
        Self { id: toast.id, place: toast.place.clone(), failure }
    }
}

/// The places to draw, from the top: those of messages gone too while the pointer is there.
pub(super) fn places(toasts: &[Toast], cx: &App) -> Vec<(usize, Place)> {
    match cx.try_global::<Held>() {
        Some(held) if !held.0.is_empty() => held.0.iter().map(|spot| (spot.id, spot.place.clone())).collect(),
        _ => toasts.iter().map(|toast| (toast.id, toast.place.clone())).collect(),
    }
}

impl Shell {
    /// Adds a message, there for `lasts` (`None`: until something takes it away).
    pub(in crate::shell) fn push_toast(&mut self, mut toast: Toast, lasts: Option<Duration>, cx: &mut Context<Self>) {
        // The last one went under the pointer: no place is left to hold.
        if self.toasts.is_empty() {
            cx.default_global::<Held>().0.clear();
        }
        toast.stay = lasts.map(|left| Stay { left, since: cx.background_executor().now(), run: 0 });
        let held = &mut cx.default_global::<Held>().0;
        if held.is_empty() {
            self.toasts.push(toast);
            self.run_stay(self.toasts.len() - 1, cx);
        } else {
            let new = Spot::of(&toast);
            // The same failure went from there, taken away by Escape or by another note that was saved.
            match held.iter_mut().find(|spot| new.failure.is_some() && spot.failure == new.failure) {
                Some(spot) => (spot.id, toast.place) = (toast.id, spot.place.clone()),
                // Over the others, which stay where they are.
                None => held.insert(0, new),
            }
            self.toasts.push(toast);
        }
        cx.notify();
    }

    /// The message at `at` is said again: it stays where it is, there for `lasts` from now, or from when the pointer
    /// leaves the messages.
    pub(super) fn renew_toast(&mut self, at: usize, lasts: Option<Duration>, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let stay = &mut self.toasts[at].stay;
        // The timer already set is over.
        let run = stay.as_ref().map_or(0, |stay| stay.run) + 1;
        *stay = lasts.map(|left| Stay { left, since: now, run });
        if cx.default_global::<Held>().0.is_empty() {
            self.run_stay(at, cx);
        }
        cx.notify();
    }

    /// The time left to the message at `at` runs.
    fn run_stay(&mut self, at: usize, cx: &mut Context<Self>) {
        let toast = &mut self.toasts[at];
        let id = toast.id;
        let Some(stay) = &mut toast.stay else { return };
        stay.since = cx.background_executor().now();
        stay.run += 1;
        let (left, run) = (stay.left, stay.run);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(left).await;
            this.update(cx, |this, cx| {
                this.toasts.retain(|t| t.id != id || t.stay.as_ref().is_none_or(|stay| stay.run != run));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The pointer came over the messages, or left them.
    fn hold_messages(&mut self, over: bool, cx: &mut Context<Self>) {
        if over == cx.try_global::<Held>().is_some_and(|held| !held.0.is_empty()) {
            return;
        }
        let held = &mut cx.default_global::<Held>().0;
        if over {
            *held = self.toasts.iter().map(Spot::of).collect();
            let now = cx.background_executor().now();
            for stay in self.toasts.iter_mut().filter_map(|toast| toast.stay.as_mut()) {
                stay.left = stay.left.saturating_sub(now.saturating_duration_since(stay.since));
                stay.run += 1;
            }
        } else {
            held.clear();
            (0..self.toasts.len()).for_each(|at| self.run_stay(at, cx));
        }
        cx.notify();
    }

    /// Hears the pointer come over the messages drawn at `places` and leave them. A message that comes under a pointer
    /// at rest has its usual time: nobody reads it for certain.
    pub(super) fn hear_pointer(&self, places: Vec<Place>, cx: &Context<Self>) -> impl IntoElement + use<> {
        let shell = cx.weak_entity();
        let hold = move |over: bool, cx: &mut App| {
            shell.update(cx, |this, cx| this.hold_messages(over, cx)).ok();
        };
        let paint = move |_, _, window: &mut Window, _: &mut App| {
            let leave = hold.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase.capture() {
                    // The space between two of them too, on the way from one to the next.
                    let area = places.iter().map(|place| place.get()).reduce(|all, one| all.union(&one));
                    hold(area.is_some_and(|area| area.contains(&e.position)), cx);
                }
            });
            window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                if phase.capture() {
                    leave(false, cx);
                }
            });
        };
        canvas(|_, _, _| (), paint).absolute().size_0()
    }
}
