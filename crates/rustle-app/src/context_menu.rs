//! The right-click menu: what was clicked, and which items to show for it.

#![allow(dead_code)]

use std::path::PathBuf;

use iced::widget::{button, column, container, text};
use iced::{Element, Fill};

use crate::message::Message;
use crate::theme::{Colors, popup, row_button};

pub const WIDTH: f32 = 220.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    File(PathBuf),
    Folder(PathBuf),
    Empty,
    Favorite(PathBuf),
    CloudAccount(String),
}

//One item in the menu
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Open,
    OpenInNewTab,
    Cut,
    Copy,
    Paste,
    Rename,
    Trash,
    CopyPath,
    NewFolder,
    Refresh,
    ToggleHidden,
    AddFavorite,
    RemoveFavorite,
    Disconnect,
}

pub fn actions_for(target: &Target, can_paste: bool) -> Vec<MenuAction> {
    use MenuAction::*;
    match target {
        Target::File(_) => vec![Open, Cut, Copy, Rename, Trash, CopyPath],
        Target::Folder(_) => vec![
            Open,
            OpenInNewTab,
            AddFavorite,
            Cut,
            Copy,
            Rename,
            Trash,
            CopyPath,
        ],
        Target::Empty => {
            let mut items = vec![NewFolder];
            if can_paste {
                items.push(Paste);
            }
            items.push(Refresh);
            items.push(ToggleHidden);
            items
        }
        Target::Favorite(_) => vec![OpenInNewTab, RemoveFavorite],
        Target::CloudAccount(_) => vec![OpenInNewTab, Disconnect],
    }
}

fn label(action: MenuAction) -> &'static str {
    use MenuAction::*;
    match action {
        Open => "Open",
        OpenInNewTab => "Open in new tab",
        Cut => "Cut",
        Copy => "Copy",
        Paste => "Paste",
        Rename => "Rename",
        Trash => "Trash",
        CopyPath => "Copy path",
        NewFolder => "New folder",
        Refresh => "Refresh",
        ToggleHidden => "Toggle hidden",
        AddFavorite => "Add favorite",
        RemoveFavorite => "Remove favorite",
        Disconnect => "Disconnect",
    }
}

/// The menu box: one button per action, top to bottom.
pub fn view<'a>(target: &Target, can_paste: bool, c: Colors) -> Element<'a, Message> {
    let mut items = column![].spacing(2);
    for action in actions_for(target, can_paste) {
        let item = button(text(label(action)).size(13))
            .width(Fill)
            .padding([6, 12])
            .style(row_button(c))
            .on_press(Message::Menu(action));
        items = items.push(item);
    }
    container(items)
        .padding(6)
        .width(WIDTH)
        .style(popup(c))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use MenuAction::*;

    #[test]
    fn file_menu() {
        assert_eq!(
            actions_for(&Target::File("/f".into()), false),
            vec![Open, Cut, Copy, Rename, Trash, CopyPath]
        );
    }

    #[test]
    fn folder_menu() {
        assert_eq!(
            actions_for(&Target::Folder("/d".into()), false),
            vec![
                Open,
                OpenInNewTab,
                AddFavorite,
                Cut,
                Copy,
                Rename,
                Trash,
                CopyPath
            ]
        );
    }

    #[test]
    fn empty_menu_paste_only_when_clipboard() {
        assert!(!actions_for(&Target::Empty, false).contains(&Paste));
        assert_eq!(
            actions_for(&Target::Empty, true),
            vec![NewFolder, Paste, Refresh, ToggleHidden]
        );
    }
}
