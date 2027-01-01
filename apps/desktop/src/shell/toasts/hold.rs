use std::{cell::Cell, rc::Rc, time::Instant};

use gpui::{Bounds, Global, MouseExitEvent, MouseMoveEvent, canvas};

use super::*;

pub(in crate::shell) type Place = Rc<Cell<Bounds<Pixels>>>;

pub(in crate::shell) struct Stay {
    left: Duration,
    since: Instant,
    run: usize,
}

#[derive(Default)]
struct Held(Vec<Spot>);

impl Global for Held {}

struct Spot {
    id: usize,
    place: Place,
    failure: Option<String>,
}

impl Spot {
    fn of(toast: &Toast) -> Self {
        let failure = (toast.tone == Tone::Failed).then(|| toast.text.clone());
        Self { id: toast.id, place: toast.place.clone(), failure }
    }
}

pub(super) fn places(toasts: &[Toast], cx: &App) -> Vec<(usize, Place)> {
    match cx.try_global::<Held>() {
        Some(held) if !held.0.is_empty() => held.0.iter().map(|spot| (spot.id, spot.place.clone())).collect(),
        _ => toasts.iter().map(|toast| (toast.id, toast.place.clone())).collect(),
    }
}

impl Shell {
    pub(in crate::shell) fn push_toast(&mut self, mut toast: Toast, lasts: Option<Duration>, cx: &mut Context<Self>) {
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
            match held.iter_mut().find(|spot| new.failure.is_some() && spot.failure == new.failure) {
                Some(spot) => (spot.id, toast.place) = (toast.id, spot.place.clone()),
                None => held.insert(0, new),
            }
            self.toasts.push(toast);
        }
        cx.notify();
    }

    pub(super) fn renew_toast(&mut self, at: usize, lasts: Option<Duration>, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let stay = &mut self.toasts[at].stay;
        let run = stay.as_ref().map_or(0, |stay| stay.run) + 1;
        *stay = lasts.map(|left| Stay { left, since: now, run });
        if cx.default_global::<Held>().0.is_empty() {
            self.run_stay(at, cx);
        }
        cx.notify();
    }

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

    pub(super) fn hear_pointer(&self, places: Vec<Place>, cx: &Context<Self>) -> impl IntoElement + use<> {
        let shell = cx.weak_entity();
        let hold = move |over: bool, cx: &mut App| {
            shell.update(cx, |this, cx| this.hold_messages(over, cx)).ok();
        };
        let paint = move |_, _, window: &mut Window, _: &mut App| {
            let leave = hold.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase.capture() {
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
