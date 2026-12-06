//! Noticing when the user goes from the mouse to the keyboard and back.
//!
//! The runtime has no "current input family" state, so the frame source is the
//! observer: it already reads the runtime once per frame, and it turns a change
//! of family into one settings notice. Only counts and the pointer position are
//! read — never which keys are held — so nothing here can leak typed text.

use super::*;
use std::collections::VecDeque;

/// Key presses needed inside [`TYPING_WINDOW`] before the user counts as typing.
/// A single key is usually a shortcut used while the hand stays on the mouse.
const TYPING_PRESSES: usize = 2;
const TYPING_WINDOW: Duration = Duration::from_millis(1500);
/// How far (logical pixels) the pointer has to travel before the user counts as
/// back on the mouse. Small drifts from a desk bump do not switch the model.
const POINTER_TRAVEL: f64 = 48.0;

#[derive(Default)]
pub(crate) struct InputFamilyObserver {
    /// `Some(true)` typing, `Some(false)` pointer, `None` before the first change.
    family: Option<bool>,
    seeded: bool,
    last_keys: usize,
    last_buttons: usize,
    key_presses: VecDeque<Instant>,
    anchor: Option<(f64, f64)>,
    pending: Option<bool>,
}

impl InputFamilyObserver {
    /// Whether the user's latest input was typing, for the model's typing pose.
    pub(crate) fn is_typing(&self) -> bool {
        self.family == Some(true)
    }

    pub(crate) fn observe(
        &mut self,
        activity: bongocat_runtime::InputActivity,
        now: Instant,
        client: &SettingsClient,
    ) {
        if !self.seeded {
            self.seeded = true;
            self.last_keys = activity.pressed_key_count;
            self.last_buttons = activity.pressed_mouse_button_count;
            self.anchor = activity.pointer;
            return;
        }
        let key_down = activity.pressed_key_count > self.last_keys;
        let button_down = activity.pressed_mouse_button_count > self.last_buttons;
        self.last_keys = activity.pressed_key_count;
        self.last_buttons = activity.pressed_mouse_button_count;

        while self
            .key_presses
            .front()
            .is_some_and(|at| now.duration_since(*at) > TYPING_WINDOW)
        {
            self.key_presses.pop_front();
        }
        if key_down {
            self.key_presses.push_back(now);
            // Typing keeps re-anchoring the pointer, so only travel that starts
            // after the last key press counts as going back to the mouse.
            self.anchor = activity.pointer;
        }

        let moved = match (self.anchor, activity.pointer) {
            (Some((ax, ay)), Some((x, y))) => (x - ax).hypot(y - ay) >= POINTER_TRAVEL,
            (None, Some(_)) => {
                self.anchor = activity.pointer;
                false
            }
            _ => false,
        };

        let next = if button_down || moved {
            self.anchor = activity.pointer;
            self.key_presses.clear();
            Some(false)
        } else if key_down
            && (self.family == Some(true) || self.key_presses.len() >= TYPING_PRESSES)
        {
            Some(true)
        } else {
            None
        };
        if let Some(typing) = next
            && self.family != Some(typing)
        {
            self.family = Some(typing);
            self.pending = Some(typing);
        }
        if let Some(typing) = self.pending
            && client.notify_input_family_changed(typing).is_ok()
        {
            self.pending = None;
        }
    }
}
