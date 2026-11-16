//! Focused text commands and context menus. Stored state contains IDs/capabilities,
//! never field text. Delayed paste text lives only for one render pass and is
//! zeroized if the target disappears. Output passes through Application's guard.
use super::*;
use services::menu::EditCommand;

#[derive(Clone, Copy)]
struct Target {
    id: Id,
    viewport: egui::ViewportId,
    epoch: u64,
    seen_pass: u64,
    selected: bool,
    enabled: bool,
    masked: bool,
    undo: bool,
    redo: bool,
}
impl Target {
    fn permits(self, command: EditCommand) -> bool {
        self.enabled
            && match command {
                EditCommand::Undo => self.undo,
                EditCommand::Redo => self.redo,
                EditCommand::Copy | EditCommand::Cut => self.selected && !self.masked,
                EditCommand::Paste | EditCommand::SelectAll => true,
            }
    }
}
#[derive(Clone, Copy)]
struct Pending {
    target: Target,
    command: EditCommand,
    queued_pass: u64,
}
#[derive(Clone, Copy)]
struct Paste {
    target: Target,
    requested: f64,
}
#[derive(Clone)]
struct Delivery {
    target: Target,
    text: Arc<std::sync::Mutex<Option<Zeroizing<String>>>>,
}
/// Owns a delayed OS paste for this render pass only. Unused text is zeroized
/// even when a dialog vanishes or rendering returns early.
pub struct PastePass {
    ctx: egui::Context,
    delivery: Option<Delivery>,
}
impl Drop for PastePass {
    fn drop(&mut self) {
        if let Some(delivery) = self.delivery.take() {
            delivery.text.lock().unwrap().take();
            self.ctx.data_mut(|d| d.remove::<Delivery>(key("delivery")));
        }
    }
}
pub fn begin(ctx: &egui::Context) -> PastePass {
    let mut pass = PastePass {
        ctx: ctx.clone(),
        delivery: None,
    };
    let has_paste = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
    let reject = ctx
        .data(|d| d.get_temp::<bool>(key("reject-paste")))
        .unwrap_or(false);
    let pending = ctx
        .data(|d| d.get_temp::<Paste>(key("paste")))
        .filter(|p| p.target.viewport == ctx.viewport_id());
    if reject && has_paste {
        ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(_))));
        ctx.data_mut(|d| d.remove::<bool>(key("reject-paste")));
        return pass;
    }
    if let Some(paste) = pending {
        let valid = paste.target.epoch == epoch(ctx)
            && ctx.input(|i| i.time) - paste.requested <= 5.0
            && ctx.memory(|m| m.focused() == Some(paste.target.id));
        if has_paste {
            // Remove replies before any widget can autofocus or consume them.
            let mut text = None;
            ctx.input_mut(|i| {
                i.events.retain_mut(|event| {
                    if let egui::Event::Paste(value) = event {
                        let value = Zeroizing::new(std::mem::take(value));
                        if valid {
                            text = Some(value);
                        }
                        false
                    } else {
                        true
                    }
                });
            });
            ctx.data_mut(|d| d.remove::<Paste>(key("paste")));
            if let Some(text) = text {
                let delivery = Delivery {
                    target: paste.target,
                    text: Arc::new(std::sync::Mutex::new(Some(text))),
                };
                ctx.data_mut(|d| d.insert_temp(key("delivery"), delivery.clone()));
                pass.delivery = Some(delivery);
            }
        } else if !valid {
            ctx.data_mut(|d| {
                d.remove::<Paste>(key("paste"));
                d.insert_temp(key("reject-paste"), true);
            });
        }
    }
    pass
}
fn key(name: &str) -> Id {
    Id::unique(("text-edit-menu", name))
}
fn epoch(ctx: &egui::Context) -> u64 {
    ctx.data(|d| d.get_temp::<u64>(key("epoch")))
        .unwrap_or_default()
}
fn active(ctx: &egui::Context) -> Option<Target> {
    ctx.data(|d| d.get_temp::<Target>(key("active")))
        .filter(|t| {
            t.epoch == epoch(ctx)
                && ctx.cumulative_pass_nr_for(t.viewport) <= t.seen_pass.saturating_add(1)
        })
}
pub fn menu_state(ctx: &egui::Context, state: &mut services::menu::MenuState) {
    if let Some(t) = active(ctx) {
        state.can_undo = t.permits(EditCommand::Undo);
        state.can_redo = t.permits(EditCommand::Redo);
        state.can_cut = t.permits(EditCommand::Cut);
        state.can_copy = t.permits(EditCommand::Copy);
        state.can_paste = t.permits(EditCommand::Paste);
        state.can_select_all = t.permits(EditCommand::SelectAll);
    }
}
pub fn queue(ctx: &egui::Context, command: EditCommand) {
    if let Some(target) = active(ctx).filter(|t| t.permits(command)) {
        let queued_pass = ctx.cumulative_pass_nr_for(target.viewport);
        ctx.data_mut(|d| {
            d.insert_temp(
                key("pending"),
                Pending {
                    target,
                    command,
                    queued_pass,
                },
            )
        });
        ctx.request_repaint_of(target.viewport);
    }
}
pub fn paste_pending(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Paste>(key("paste")).is_some())
}
pub fn reset(ctx: &egui::Context, generation: u64, reject_paste: bool) {
    ctx.data_mut(|d| {
        d.insert_temp(key("epoch"), generation);
        if reject_paste {
            d.insert_temp(key("reject-paste"), true);
        }
    });
}
fn label(command: EditCommand) -> String {
    match command {
        EditCommand::Undo => crate::fl!("menu-edit-undo"),
        EditCommand::Redo => crate::fl!("menu-edit-redo"),
        EditCommand::Cut => crate::fl!("menu-edit-cut"),
        EditCommand::Copy => crate::fl!("menu-edit-copy"),
        EditCommand::Paste => crate::fl!("menu-edit-paste"),
        EditCommand::SelectAll => crate::fl!("menu-edit-select-all"),
    }
}
fn key_event(key: Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    }
}
/// Called only by the exact target widget, before its TextEdit sees input.
fn apply(ctx: &egui::Context, id: Id, enabled: bool) {
    let viewport = ctx.viewport_id();
    if let Some(delivery) = ctx
        .data(|d| d.get_temp::<Delivery>(key("delivery")))
        .filter(|d| d.target.id == id && d.target.viewport == viewport)
        && let Some(text) = delivery.text.lock().unwrap().take()
        && enabled
        && delivery.target.epoch == epoch(ctx)
    {
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.input_mut(|i| i.events.push(egui::Event::Paste(text.to_string())));
    }
    let Some(p) = ctx
        .data(|d| d.get_temp::<Pending>(key("pending")))
        .filter(|p| p.target.id == id && p.target.viewport == viewport)
    else {
        return;
    };
    ctx.data_mut(|d| d.remove::<Pending>(key("pending")));
    if !enabled
        || p.target.epoch != epoch(ctx)
        || ctx.cumulative_pass_nr() > p.queued_pass.saturating_add(1)
        || !p.target.permits(p.command)
    {
        return;
    }
    ctx.memory_mut(|m| m.request_focus(id));
    let event = match p.command {
        EditCommand::Undo => key_event(Key::Z),
        EditCommand::Redo => key_event(Key::Y),
        EditCommand::Cut => egui::Event::Cut,
        EditCommand::Copy => egui::Event::Copy,
        EditCommand::SelectAll => key_event(Key::A),
        EditCommand::Paste => {
            let requested = ctx.input(|i| i.time);
            ctx.data_mut(|d| {
                d.remove::<bool>(key("reject-paste"));
                d.insert_temp(
                    key("paste"),
                    Paste {
                        target: p.target,
                        requested,
                    },
                );
            });
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            return;
        }
    };
    ctx.input_mut(|i| i.events.push(event));
}

pub struct Field<'a> {
    edit: egui::TextEdit<'a>,
    id: Option<Id>,
    clear_history: bool,
    masked: bool,
}
pub fn edit(edit: egui::TextEdit<'_>, clear_history: bool, masked: bool) -> Field<'_> {
    Field {
        edit,
        id: None,
        clear_history,
        masked,
    }
}
impl Field<'_> {
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }
}
impl egui::Widget for Field<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let id = self.id.unwrap_or_else(|| {
            let id = ui.next_auto_id();
            ui.skip_ahead_auto_ids(1);
            id
        });
        apply(ui.ctx(), id, ui.is_enabled());
        let mut output = self.edit.id(id).show(ui);
        let response = output.response.response;
        let range = output.state.cursor.char_range();
        let (undo, redo) = if self.clear_history || self.masked {
            output.state.clear_undoer();
            (false, false)
        } else {
            let undoer = output.state.undoer();
            let current = (range.unwrap_or_default(), output.galley.text().to_owned());
            (undoer.has_undo(&current), undoer.has_redo(&current))
        };
        output.state.store(ui.ctx(), id);
        let target = Target {
            id,
            viewport: ui.ctx().viewport_id(),
            epoch: epoch(ui.ctx()),
            seen_pass: ui.ctx().cumulative_pass_nr(),
            selected: range.is_some_and(|r| !r.is_empty()),
            enabled: ui.is_enabled(),
            masked: self.masked,
            undo,
            redo,
        };
        if response.has_focus() || response.secondary_clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(key("active"), target));
        } else if active(ui.ctx()).is_some_and(|t| t.id == id && t.viewport == target.viewport) {
            if egui::Popup::is_any_open(ui.ctx()) {
                ui.ctx().data_mut(|d| d.insert_temp(key("active"), target));
            } else {
                ui.ctx().data_mut(|d| d.remove::<Target>(key("active")));
            }
        }
        response.context_menu(|ui| {
            for command in [
                EditCommand::Undo,
                EditCommand::Redo,
                EditCommand::Cut,
                EditCommand::Copy,
                EditCommand::Paste,
                EditCommand::SelectAll,
            ] {
                if matches!(command, EditCommand::Cut | EditCommand::SelectAll) {
                    ui.separator();
                }
                if ui
                    .add_enabled(target.permits(command), egui::Button::new(label(command)))
                    .clicked()
                {
                    ui.ctx().data_mut(|d| d.insert_temp(key("active"), target));
                    queue(ui.ctx(), command);
                    ui.close();
                }
            }
        });
        response
    }
}
pub fn singleline(ui: &mut egui::Ui, value: &mut String) -> egui::Response {
    ui.add(edit(egui::TextEdit::singleline(value), false, false))
}
