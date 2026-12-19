//! The right-click menu: what was clicked, and which items to show for it.

#![allow(dead_code)]

use std::path::PathBuf;



#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    File(PathBuf),
    Folder(PathBuf),
    Empty,
    Favorite(PathBuf),
    CloudAccount(String),
}

//One time in menu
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
