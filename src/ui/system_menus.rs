//! The menus of the editor in the menu bar of macOS.

use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

use eframe::egui;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

use crate::app::{Action, CelesteMapEditor};
use crate::language::t;
use crate::ui::menus::{self, Entry, Item};

const QUIT: &str = "quit";

/// Label, keys, whether it can be clicked and whether it is checked. Lines have none.
type Shown = Option<(String, String, bool, Option<bool>)>;

pub struct SystemMenus {
    /// What the bar shows, one list of entries per menu.
    shown: Vec<Vec<Shown>>,
    clicks: Receiver<String>,
    _bar: Option<Menu>,
}

impl SystemMenus {
    fn new(ctx: &egui::Context) -> Self {
        let (sender, clicks) = channel();
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let _ = sender.send(event.id.0.to_string());
            ctx.request_repaint();
        })));
        Self { shown: Vec::new(), clicks, _bar: None }
    }
}

/// Runs what was clicked, then shows the menus as they are now.
pub fn update(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let mut system = editor.system_menus.take().unwrap_or_else(|| SystemMenus::new(ctx));
    for id in system.clicks.try_iter() {
        if id == QUIT {
            editor.request(Action::Quit);
        } else if let Some(item) = find(editor, &id) {
            (item.run)(editor, ctx);
        }
    }
    let menus = menus::all(editor);
    let shown: Vec<Vec<Shown>> =
        menus.iter().map(|menu| menu.entries.iter().map(summary).collect()).collect();
    if shown != system.shown {
        match build(&menus) {
            Ok(bar) => system._bar = Some(bar),
            Err(e) => log::warn!("Menu bar not updated: {e}"),
        }
        system.shown = shown;
    }
    editor.system_menus = Some(system);
}

fn summary(entry: &Entry) -> Shown {
    match entry {
        Entry::Line => None,
        Entry::Item(item) => {
            Some((item.label.clone(), item.keys.clone(), item.enabled, item.checked))
        }
    }
}

/// Entries are known by their place, such as `View/3`.
fn find(editor: &CelesteMapEditor, id: &str) -> Option<Item> {
    let (title, index) = id.split_once('/')?;
    let menu = menus::all(editor).into_iter().find(|menu| menu.title == title)?;
    match menu.entries.into_iter().nth(index.parse().ok()?)? {
        Entry::Item(item) if item.enabled => Some(item),
        _ => None,
    }
}

fn build(menus: &[menus::Menu]) -> muda::Result<Menu> {
    let bar = Menu::new();
    let quit = Accelerator::new(Modifiers::META, Code::KeyQ);
    bar.append(&Submenu::with_items(
        "Summit",
        true,
        &[
            &PredefinedMenuItem::about(Some(t("About Summit")), None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(Some(t("Hide Summit"))),
            &PredefinedMenuItem::hide_others(Some(t("Hide others"))),
            &PredefinedMenuItem::show_all(Some(t("Show all"))),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(QUIT, t("Quit Summit"), true, Some(quit)),
        ],
    )?)?;
    for menu in menus {
        let submenu = Submenu::new(menu.title, true);
        for (index, entry) in menu.entries.iter().enumerate() {
            submenu.append(native(entry, format!("{}/{index}", menu.title)).as_ref())?;
        }
        bar.append(&submenu)?;
    }
    bar.init_for_nsapp();
    Ok(bar)
}

fn native(entry: &Entry, id: String) -> Box<dyn IsMenuItem> {
    let Entry::Item(Item { label, enabled, checked, keys, .. }) = entry else {
        return Box::new(PredefinedMenuItem::separator());
    };
    match checked {
        Some(checked) => Box::new(CheckMenuItem::with_id(id, label, *enabled, *checked, accelerator(keys))),
        None => Box::new(MenuItem::with_id(id, label, *enabled, accelerator(keys))),
    }
}

/// Keys without Cmd would be taken from text fields, and so would those that edit text.
fn accelerator(keys: &str) -> Option<Accelerator> {
    const EDIT_TEXT: [&str; 4] = ["Cmd Z", "Shift Cmd Z", "Cmd C", "Cmd A"];
    if !keys.contains("Cmd ") || EDIT_TEXT.contains(&keys) {
        return None;
    }
    keys.replace(' ', "+").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_bar_leaves_typing_alone() {
        assert!(accelerator("Cmd G").is_some() && accelerator("Shift Cmd G").is_some());
        for keys in ["", "R", "Shift H", "F5", "Cmd C", "Cmd Z"] {
            assert!(accelerator(keys).is_none(), "{keys}");
        }
    }
}
