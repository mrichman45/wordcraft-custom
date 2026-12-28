//! Table Layout › Delete › Delete Cells…, as in Word: the selected cells go, and the cells to
//! their right shift left, or the cells below them shift up, or their whole rows or columns go.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use wordcraft_doc::props::VMerge;
use wordcraft_doc::{Cell, Table};

use super::clear::{cell_prefix, guard_delete, text_spans};
use super::layout::fix_caret;
use super::structure::{del_col, del_row, del_table};
use super::{cell, selected_cells};
use crate::cmd::sel_result;
use crate::{CmdError, CmdResult, Selection, Session, p};
use wordcraft_doc::{Path, Pos};

/// What Delete Cells does with the space the cells leave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    Left,
    Up,
    Row,
    Column,
}

impl Shift {
    fn parse(v: &Value) -> Result<Shift, CmdError> {
        Ok(match p::str(v, "shift").unwrap_or("left") {
            "left" => Shift::Left,
            "up" => Shift::Up,
            "row" | "rows" => Shift::Row,
            "column" | "columns" => Shift::Column,
            other => return Err(CmdError::Params(format!("shift `{other}`: left, up, row or column"))),
        })
    }
}

/// Whether Backspace should ask, as Word's Backspace over selected cells does: whole cells are
/// selected in a table, but not whole rows, whole columns or the whole table (those it deletes).
pub fn backspace_asks(s: &Session) -> bool {
    let Some(cr) = s.cell_range() else { return false };
    let Some((tp, _, _)) = s.sel.focus.path.cell() else { return false };
    if cr.story != s.sel.focus.story || cr.table != tp {
        return false;
    }
    let Some(t) = s.doc.table(cr.story, &tp) else { return false };
    let (last_row, last_col) = (t.rows.len().saturating_sub(1), t.cols().saturating_sub(1));
    !(cr.cols == (0, last_col) || cr.rows == (0, last_row)) && !cr.cells(t).is_empty()
}

pub(super) fn delete_cells(s: &mut Session, v: &Value) -> CmdResult {
    match Shift::parse(v)? {
        Shift::Row => del_row(s, &Value::Null),
        Shift::Column => del_col(s, &Value::Null),
        shift => shift_cells(s, shift),
    }
}

fn shift_cells(s: &mut Session, shift: Shift) -> CmdResult {
    let (tp, fr, fc) = cell(s)?;
    let story = s.sel.focus.story;
    let mut picked: Vec<(usize, usize)> = selected_cells(s);
    if picked.is_empty() {
        picked.push((fr, fc));
    }
    let t = s.doc.table(story, &tp).ok_or_else(|| CmdError::Failed("no table".into()))?;
    picked.retain(|&(r, c)| t.rows.get(r).is_some_and(|row| c < row.cells.len()));
    if picked.is_empty() {
        return fix_caret(s, &tp, fr, fc);
    }
    let (r0, c0) = picked.iter().copied().min().unwrap_or((fr, fc));
    if shift == Shift::Up && has_merges(t) {
        return Err(CmdError::Failed("cells can't shift up in a table with merged cells; shift them left, or delete whole rows".into()));
    }
    // Every selected cell gone: the table goes, as in Word.
    let total: usize = t.rows.iter().map(|row| row.cells.len()).sum();
    if picked.len() >= total {
        return del_table(s, &Value::Null);
    }
    // Their text first, so Track Changes can mark it deleted instead.
    let prefixes: Vec<Vec<u32>> = picked.iter().map(|&(r, c)| cell_prefix(&tp, r, c)).collect();
    let spans = text_spans(s, story, &prefixes);
    if let Some(done) = guard_delete(s, &spans)? {
        return Ok(done);
    }
    let t = s.doc.table_mut(story, &tp)?;
    match shift {
        Shift::Left => shift_left(t, &picked),
        _ => shift_up(t, &picked),
    }
    if t.rows.is_empty() {
        return del_table(s, &Value::Null);
    }
    fix_caret(s, &tp, r0, c0)
}

/// Shift cells left: each row loses its selected cells; a row left with none goes.
fn shift_left(t: &mut Table, picked: &[(usize, usize)]) {
    let mut by_row: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for &(r, c) in picked {
        by_row.entry(r).or_default().insert(c);
    }
    for (&r, cols) in by_row.iter().rev() {
        let Some(row) = t.rows.get_mut(r) else { continue };
        for &c in cols.iter().rev() {
            if c < row.cells.len() {
                row.cells.remove(c);
            }
        }
        if row.cells.is_empty() {
            t.delete_row(r);
        }
    }
}

/// Shift cells up: in each column, the cells below the selected ones move up into their place
/// (with their text and formatting, keeping the column's widths), and empty cells fill the
/// bottom, so the table keeps its rows, as in Word.
fn shift_up(t: &mut Table, picked: &[(usize, usize)]) {
    let mut by_col: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for &(r, c) in picked {
        by_col.entry(c).or_default().insert(r);
    }
    for (&c, gone) in &by_col {
        let Some(&top) = gone.iter().next() else { continue };
        let rows = t.rows.len();
        // The column's cells from the top selected row down, without the selected ones.
        let mut kept: Vec<Cell> = Vec::new();
        for r in top..rows {
            if gone.contains(&r) {
                continue;
            }
            if let Some(cell) = t.rows.get(r).and_then(|row| row.cells.get(c)) {
                kept.push(cell.clone());
            }
        }
        let mut kept = kept.into_iter();
        for r in top..rows {
            let Some(slot) = t.rows.get_mut(r).and_then(|row| row.cells.get_mut(c)) else { continue };
            let (width, width_pct) = (slot.props.width, slot.props.width_pct);
            let mut next = kept.next().unwrap_or_else(|| {
                let mut empty = Cell::empty();
                empty.props.borders = slot.props.borders.clone();
                empty
            });
            next.props.width = width;
            next.props.width_pct = width_pct;
            *slot = next;
        }
    }
}

/// Whether any cell spans columns or rows, which shifting up can't keep straight.
fn has_merges(t: &Table) -> bool {
    t.rows.iter().flat_map(|row| row.cells.iter()).any(|c| c.span() > 1 || c.props.vmerge != VMerge::None)
}

/// Backspace or Delete with a selection that starts in a table's rows and runs on past the
/// table (or starts above it and ends in its rows): as in Word, the rows it touches are deleted,
/// not just emptied, and so is the text it covers outside the table. Rows down to the table's
/// last (or up from its first) all go; when that is every row, the table goes. `None` for any
/// other selection, and with Track Changes on (the text is marked deleted as usual).
pub(crate) fn delete_rows_across(s: &mut Session) -> Option<CmdResult> {
    if s.doc.settings.track_changes {
        return None;
    }
    let (a, b) = s.sel.ordered();
    if a == b || a.story != b.story {
        return None;
    }
    let story = a.story;
    let in_table = |p: &wordcraft_doc::Pos| p.path.0.len() >= 4 && s.doc.table(story, &Path(vec![p.path.0[0]])).is_some();
    let top = |p: &wordcraft_doc::Pos| p.path.0.first().copied();
    let (ta, tb) = (top(&a)?, top(&b)?);
    if ta == tb {
        return None;
    }
    if in_table(&a) && b.path.0.len() == 1 && tb > ta {
        // From row r0 of the table to text after it.
        let tp = Path(vec![ta]);
        let r0 = *a.path.0.get(1)? as usize;
        Some(across(s, story, &tp, Rows::From(r0), Some((Pos { story, path: Path(vec![ta + 1]), off: 0 }, b.clone())), Pos { story, path: Path(vec![ta + 1]), off: 0 }))
    } else if in_table(&b) && a.path.0.len() == 1 && ta < tb {
        // From text above the table to row r1 of it.
        let tp = Path(vec![tb]);
        let r1 = *b.path.0.get(1)? as usize;
        if s.doc.table(story, &tp).is_some_and(|t| r1 + 1 >= t.rows.len()) {
            return None;
        }
        let end_above = s.doc.clamp(&Pos { story, path: Path(vec![tb.checked_sub(1)?]), off: usize::MAX });
        Some(across(s, story, &tp, Rows::UpTo(r1), Some((a.clone(), end_above)), a.clone()))
    } else {
        None
    }
}

enum Rows {
    From(usize),
    UpTo(usize),
}

fn across(s: &mut Session, story: wordcraft_doc::StoryRef, tp: &Path, rows: Rows, text: Option<(Pos, Pos)>, caret: Pos) -> CmdResult {
    super::super::controls::check_delete(s, &s.sel.ordered().0, &s.sel.ordered().1)?;
    let n = s.doc.table(story, tp).map_or(0, |t| t.rows.len());
    let (lo, hi) = match rows {
        Rows::From(r) => (r.min(n), n),
        Rows::UpTo(r) => (0, (r + 1).min(n)),
    };

    let text_after = matches!(rows, Rows::From(_));
    // The text after the table first, so the table's path stays put.
    if text_after
        && let Some((x, y)) = &text
        && x < y
    {
        s.doc.delete_range(x, y)?;
    }
    if lo == 0 && hi >= n {
        s.doc.remove_block(story, tp)?;
    } else {
        let t = s.doc.table_mut(story, tp)?;
        for r in (lo..hi).rev() {
            t.delete_row(r);
        }
    }
    // The text above the table last: it comes before the table, so nothing moves under it.
    if !text_after
        && let Some((x, y)) = &text
        && x < y
    {
        s.doc.delete_range(x, y)?;
    }
    s.column = None;
    s.sel = Selection::caret(s.doc.clamp(&caret));
    sel_result(s)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wordcraft_doc::{Document, Path, StoryRef};

    use crate::Session;
    use crate::cmd::table::cell_text;

    /// A 3×3 table with cells a…i, the caret in it.
    fn table() -> Session {
        let mut s = Session::new(Document::new());
        s.run("insert.table", &json!({"rows": 3, "cols": 3})).unwrap();
        for (i, ch) in "abcdefghi".chars().enumerate() {
            if i > 0 {
                s.run("text.tab", &json!({})).unwrap();
            }
            s.run("text.insert", &json!({"text": ch.to_string()})).unwrap();
        }
        s
    }

    /// Tab in the last cell adds a row like the one it leaves: each new cell keeps the paragraph
    /// style and indents of the cell above (a "Table Paragraph" layout from a PDF conversion),
    /// so typed text lines up with the rows above, the same as Insert Row Below.
    #[test]
    fn tab_insert_row_keeps_each_cells_paragraph_formatting() {
        let mut s = table();
        let ti = at(&s);
        {
            let wordcraft_doc::Block::Table(t) = std::sync::Arc::make_mut(&mut s.doc.body[ti]) else { panic!() };
            for (c, cell) in t.rows[2].cells.iter_mut().enumerate() {
                let wordcraft_doc::Block::Para(p) = std::sync::Arc::make_mut(&mut cell.blocks[0]) else { panic!() };
                p.props.style = Some("TableParagraph".into());
                p.props.indent_left = Some(5.0 + c as f32);
                p.props.indent_first = Some(2.0 * c as f32);
            }
        }
        let tab = |s: &mut Session| s.run("text.tab", &json!({})).unwrap();
        tab(&mut s);
        for w in ["x", "y", "z"] {
            s.run("text.insert", &json!({"text": w})).unwrap();
            if w != "z" {
                tab(&mut s);
            }
        }
        let t = s.doc.body[ti].as_table().unwrap();
        assert_eq!(t.rows.len(), 4);
        for c in 0..3 {
            let (above, new) = (t.rows[2].cells[c].blocks[0].as_para().unwrap(), t.rows[3].cells[c].blocks[0].as_para().unwrap());
            assert_eq!(new.props.style, above.props.style, "cell {c}");
            assert_eq!((new.props.indent_left, new.props.indent_first), (above.props.indent_left, above.props.indent_first), "cell {c}");
        }
        assert_eq!(grid(&s)[3], "xyz");
    }

    fn at(s: &Session) -> usize {
        s.doc.body.iter().position(|b| b.as_table().is_some()).expect("a table")
    }

    fn grid(s: &Session) -> Vec<String> {
        let Some(t) = s.doc.body.iter().find_map(|b| b.as_table()) else { return Vec::new() };
        t.rows
            .iter()
            .map(|row| row.cells.iter().map(|c| cell_text(c).trim().to_string()).map(|x| if x.is_empty() { "_".into() } else { x }).collect::<String>())
            .collect()
    }

    /// Select the cells from (r0, c0) to (r1, c1).
    fn select(s: &mut Session, from: (usize, usize), to: (usize, usize)) {
        let tp = Path(vec![at(s) as u32]);
        crate::cmd::table::select_range(s, StoryRef::Body, &tp, (from.0, to.0), (from.1, to.1)).unwrap();
    }

    #[test]
    fn shift_left_removes_the_cells_and_pulls_the_rest_over() {
        let mut s = table();
        assert_eq!(grid(&s), ["abc", "def", "ghi"]);
        select(&mut s, (0, 0), (1, 0));
        s.run("table.deleteCells", &json!({"shift": "left"})).unwrap();
        assert_eq!(grid(&s), ["bc", "ef", "ghi"]);
    }

    #[test]
    fn shift_up_pulls_the_cells_below_up() {
        let mut s = table();
        select(&mut s, (0, 1), (0, 1));
        s.run("table.deleteCells", &json!({"shift": "up"})).unwrap();
        assert_eq!(grid(&s), ["aec", "dhf", "g_i"]);
    }

    #[test]
    fn entire_row_and_entire_column() {
        let mut s = table();
        select(&mut s, (1, 1), (1, 1));
        s.run("table.deleteCells", &json!({"shift": "row"})).unwrap();
        assert_eq!(grid(&s), ["abc", "ghi"]);
        select(&mut s, (0, 0), (0, 0));
        s.run("table.deleteCells", &json!({"shift": "column"})).unwrap();
        assert_eq!(grid(&s), ["bc", "hi"]);
    }

    #[test]
    fn every_cell_deletes_the_table() {
        let mut s = table();
        select(&mut s, (0, 0), (2, 2));
        s.run("table.deleteCells", &json!({"shift": "left"})).unwrap();
        assert!(grid(&s).is_empty(), "{:?}", grid(&s));
    }

    #[test]
    fn backspace_asks_for_some_cells_but_not_whole_rows_or_columns() {
        let mut s = table();
        select(&mut s, (0, 0), (1, 1));
        assert!(super::backspace_asks(&s));
        select(&mut s, (1, 0), (1, 2));
        assert!(!super::backspace_asks(&s), "a whole row");
        select(&mut s, (0, 2), (2, 2));
        assert!(!super::backspace_asks(&s), "a whole column");
    }

    fn select_across(s: &mut Session, from: (usize, usize), after_table: bool) {
        let t = at(s) as u32;
        let a = wordcraft_doc::Pos { story: StoryRef::Body, path: Path(vec![t, from.0 as u32, from.1 as u32, 0]), off: 0 };
        let b = wordcraft_doc::Pos { story: StoryRef::Body, path: Path(vec![if after_table { t + 1 } else { t.saturating_sub(1) }]), off: 0 };
        s.sel = if after_table { crate::Selection { anchor: a, focus: b } } else { crate::Selection { anchor: b, focus: a } };
    }

    #[test]
    fn backspace_over_rows_and_the_line_after_the_table_deletes_the_rows() {
        let mut s = table();
        s.run("caret.docEnd", &json!({})).unwrap();
        select_across(&mut s, (1, 0), true);
        s.run("text.backspace", &json!({})).unwrap();
        assert_eq!(grid(&s), ["abc"], "rows 2 and 3 go, not just their text");
        let mut s = table();
        select_across(&mut s, (0, 1), true);
        s.run("text.delete", &json!({})).unwrap();
        assert!(grid(&s).is_empty(), "every row: the table goes");
    }

    #[test]
    fn backspace_from_above_the_table_into_its_rows_deletes_them() {
        let mut s = table();
        let t = at(&s);
        if t == 0 {
            // Room for a line above the table.
            s.doc.body.insert(0, wordcraft_doc::para_block(wordcraft_doc::Paragraph::new()));
        }
        select_across(&mut s, (1, 2), false);
        s.run("text.backspace", &json!({})).unwrap();
        assert_eq!(grid(&s), ["ghi"]);
    }
}
