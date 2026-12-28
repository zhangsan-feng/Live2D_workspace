//! 2D Character Library outliner and Expressions tab components hosted in the right dock.

mod characters;
mod expression;

pub(in crate::main_window) use characters::character_outliner_panel;
pub(in crate::main_window) use expression::expression_tab;
