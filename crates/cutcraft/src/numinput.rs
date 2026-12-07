//! Keeps letters out of number boxes.
//!
//! egui's number fields (DragValue, and the value box beside a Slider) turn
//! into a plain text box while you type in them, which takes any character and
//! only throws the text away when you leave the box. This plugin notices when
//! the focused widget is one of those and drops anything but a number from the
//! typed and pasted text before egui sees it. A decimal comma becomes a point.

use egui::{Context, Event, Id, RawInput, Ui, WidgetType, output::OutputEvent};

#[derive(Default)]
pub struct NumberInput {
    /// The number box that has keyboard focus, if one does.
    focused: Option<Id>,
}

pub fn install(ctx: &Context) {
    ctx.add_plugin(NumberInput::default());
}

/// `text` with only what a number can hold: digits, one sign, a decimal point
/// (a comma counts as one) and whitespace, which egui ignores.
pub fn numeric_only(text: &str) -> String {
    text.chars()
        .filter_map(|c| match c {
            '0'..='9' | '.' | '-' | '+' | ' ' => Some(c),
            ',' => Some('.'),
            '\u{2212}' => Some('-'),
            _ => None,
        })
        .collect()
}

impl egui::Plugin for NumberInput {
    fn debug_name(&self) -> &'static str {
        "number input"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let Some(id) = self.focused else { return };
        if ctx.memory(|m| m.focused()) != Some(id) {
            self.focused = None;
            return;
        }
        input.events.retain_mut(|e| match e {
            Event::Text(t) | Event::Paste(t) => {
                *t = numeric_only(t);
                !t.is_empty()
            }
            _ => true,
        });
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        let focused = ctx.memory(|m| m.focused());
        // a number box reports itself when it's clicked or tabbed into
        let number_box = ctx.output(|o| {
            o.events.iter().rev().find_map(|e| match e {
                OutputEvent::Clicked(w) | OutputEvent::FocusGained(w) => Some(w.typ == WidgetType::DragValue),
                _ => None,
            })
        });
        match number_box {
            Some(true) => self.focused = focused,
            Some(false) => self.focused = None,
            None if focused != self.focused => self.focused = None,
            None => {}
        }
    }
}
