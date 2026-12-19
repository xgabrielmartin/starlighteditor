use crate::domain::background::{Kind, Levels, KINDS_COUNT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaretShape {
    Line,
    Block,
    Underscore,
}

impl CaretShape {
    pub(crate) fn name(self) -> &'static str {
        match self {
            CaretShape::Line => "line",
            CaretShape::Block => "block",
            CaretShape::Underscore => "underscore",
        }
    }
    pub(crate) fn parse(s: &str) -> Option<CaretShape> {
        [CaretShape::Line, CaretShape::Block, CaretShape::Underscore].into_iter().find(|c| c.name() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileView {
    Icon,
    List,
    Column,
}

impl FileView {
    pub(crate) fn name(self) -> &'static str {
        match self {
            FileView::Icon => "icon",
            FileView::List => "list",
            FileView::Column => "column",
        }
    }
    pub(crate) fn parse(s: &str) -> Option<FileView> {
        match s {
            "icon" => Some(FileView::Icon),
            "list" => Some(FileView::List),
            "column" => Some(FileView::Column),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Settings {
    pub(crate) background: Kind,
    pub(crate) levels: [Levels; KINDS_COUNT],
    pub(crate) line_numbers: bool,
    pub(crate) soft_wrap: bool,
    pub(crate) pause_while_typing: bool,
    pub(crate) theme: String,
    pub(crate) transparent: bool,
    pub(crate) file_view: FileView,
    pub(crate) show_hidden_files: bool,
    pub(crate) cursor: CaretShape,
    pub(crate) cursor_blink: u8,
    pub(crate) language: String,
}
