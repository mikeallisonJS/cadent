"""The History window's own look (`cadent/history_ui.py`).

What it does is covered where the history itself is tested, and its accessible
names by the walk in `test_a11y_coverage.py`. This file is about the window
being one of Cadent's: it predates the stylesheet, and until it claimed the
theme's background its themed controls sat on whatever the platform palette
happened to be — light text on a light window, under the dark column.
"""

import pytest

from cadent.history import History
from cadent.history_ui import EMPTY_HISTORY, DetailDialog, HistoryWindow
from cadent.theme.tokens import tokens

LONG = ("thanks for the quick turnaround i will review the pull request this "
        "evening and merge it if the checks are green")


@pytest.fixture
def history(tmp_path):
    h = History(tmp_path / "history.db")
    h.add(LONG, LONG.capitalize() + ".", 4.0, "notepad.exe", "cleanup")
    h.add("remind me to book the dentist", None, 2.0, "notepad.exe", "raw")
    return h


def shown(styled, widget):
    widget.show()
    styled.processEvents()
    return widget


def corner_colour(widget) -> str:
    return widget.grab().toImage().pixelColor(2, 2).name()


def test_the_history_window_is_painted_in_the_theme(styled, history):
    window = shown(styled, HistoryWindow(history))
    assert corner_colour(window) == tokens("dark")["bg"]


def test_the_detail_dialog_is_painted_in_the_theme(styled, history):
    dialog = shown(styled, DetailDialog(history.search("")[0]))
    assert corner_colour(dialog) == tokens("dark")["bg"]


def test_a_timestamp_is_never_elided(styled, history):
    """The When column is the one thing every row has in full, and at a fixed
    default width it read `2026-12-2…` on every row."""
    table = shown(styled, HistoryWindow(history)).table
    for column in (0, 1, 2):
        assert table.columnWidth(column) >= table.sizeHintForColumn(column)


def test_the_text_column_takes_the_room_that_is_left(styled, history):
    table = shown(styled, HistoryWindow(history)).table
    fitted = sum(table.columnWidth(column) for column in (0, 1, 2))
    assert table.columnWidth(3) == table.viewport().width() - fitted


def test_rows_are_divided_by_one_line_not_two(styled, history):
    """The stylesheet rules each row off; with the grid on as well, every cell
    wore a second line beside the first."""
    table = shown(styled, HistoryWindow(history)).table
    assert not table.showGrid()
    assert table.verticalHeader().isHidden()


def test_an_empty_history_says_so(styled, tmp_path):
    window = shown(styled, HistoryWindow(History(tmp_path / "empty.db")))
    assert window.empty.isVisible()
    assert window.empty.text() == EMPTY_HISTORY


def test_a_search_with_no_matches_is_not_an_empty_history(styled, history):
    window = shown(styled, HistoryWindow(history))
    assert not window.empty.isVisible()
    window.search_box.setText("no dictation says this")
    assert window.table.rowCount() == 0
    assert not window.empty.isVisible()


def test_both_deletes_are_marked_as_destructive(styled, history):
    """Settings marks every Remove the same way; a delete that cannot be
    undone should not be the plainer of the two."""
    window = HistoryWindow(history)
    assert window.delete_btn.objectName() == "Danger"
    assert window.delete_all_btn.objectName() == "Danger"
