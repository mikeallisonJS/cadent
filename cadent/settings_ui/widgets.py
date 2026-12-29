"""The building blocks every pane is made of (spec §5.1, §8.3).

Stock Qt controls do not pass — every indicator is QSS-restyled, and three of
them are generated pixmaps. But the *semantics* underneath are untouched:
a restyled QCheckBox still reports the CheckBox role, which is what makes
screen-reader support correct by construction.

What is not free is the name. `row()` is the one card-row factory, and it
binds the visible label to its control as a buddy — so a control built here
can never report `name=''`. The enforcement is a test that walks every window
and asserts none does; the factory is what makes passing it the default.
"""

from __future__ import annotations

import math
from collections.abc import Callable
from pathlib import Path

from PySide6.QtCore import QEvent, QObject, QRect, Qt
from PySide6.QtGui import QFontMetricsF, QKeySequence, QPalette, QShortcut
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QFrame,
    QHBoxLayout,
    QHeaderView,
    QLabel,
    QPushButton,
    QStyle,
    QStyleOptionComboBox,
    QStylePainter,
    QTableView,
    QVBoxLayout,
    QWidget,
)

from .. import a11y, platform
from ..theme.manager import high_contrast_active, tracked_caps

COMBO_CHARS = 22
COLUMN_MIN_WIDTH = 72
WINDOW_BANNER = "WindowBanner"


def open_in_explorer(path: Path) -> None:
    """Show a file in the user's own editor/shell. Never blocks the UI.

    Every "Open <file>" link in Settings goes through here — three panes want
    it, so it belongs with the shared widgets rather than in whichever pane
    happened to need it first.
    """
    platform.current().desktop.open_path(path)


def preview(text: str, limit: int = 90) -> str:
    """One flat line, ellipsised. Used wherever a multi-line body has to fit
    in a row."""
    flat = " ".join(text.split())
    return flat[:limit] + "…" if len(flat) > limit else flat


def label(text: str, name: str = "", wrap: bool = True) -> QLabel:
    widget = QLabel(text)
    if name:
        widget.setObjectName(name)
    widget.setWordWrap(wrap)
    return widget


def page_title(text: str) -> QLabel:
    """The pane's own name, in display type.

    Distinct from `caps()`, which names a *card* inside a pane. The sidebar
    already says which group you are in, so repeating the group here — as the
    first cut did — reads as the nav rail leaking into the page.

    The indent is pinned to zero because the stylesheet's padding under the
    title counts as a frame, and a framed QLabel indents its text by half an
    "x" — which set every title 7px to the right of the cards beneath it.
    """
    title = label(text, "PageTitle", wrap=False)
    title.setIndent(0)
    return title


def caps(text: str, t: dict, name: str = "Caps") -> QLabel:
    """Tracked capitals. Qt QSS has no letter-spacing and ignores it silently,
    so this cannot come from the stylesheet (§1.5)."""
    return tracked_caps(text, t, name)


class CappedCombo(QComboBox):
    """A combo that keeps to its share of the row.

    Stock `QComboBox` asks for the width of its widest **item** rather than of
    its current selection, and `row()` hands it what it asks for — so one real
    Windows device name (they run to 44 characters) took half the card and left
    the Microphone row's description and restart hint wrapping down a ~90px
    column (#106). Nine lines of hint reads as damage rather than as
    information, and the hint is the thing saying the change was not lost.

    **The combo's own text elides; the description does not wrap.** A truncated
    device name is still recognisable where a nine-line label is not. The cap
    is on the control and never on the model, so the whole name is still in the
    list — and it comes back as the tooltip whenever it doesn't fit.

    Named for the decision a caller has to make rather than for the slot: the
    question is *should this combo's width be capped*, and the answer is yes
    only where its items are **data** — device names, model filenames. A combo
    over a fixed set of short captions (Theme, Retention, Runtime) has nothing
    to cap and would only gain a tooltip it doesn't need.
    """

    def __init__(self) -> None:
        super().__init__()
        self.setSizeAdjustPolicy(
            QComboBox.SizeAdjustPolicy.AdjustToMinimumContentsLengthWithIcon)
        self.setMinimumContentsLength(COMBO_CHARS)
        self.currentIndexChanged.connect(lambda _i: self._update_tooltip())

    def _option(self) -> QStyleOptionComboBox:
        option = QStyleOptionComboBox()
        self.initStyleOption(option)
        return option

    def _elided(self, text: str, option: QStyleOptionComboBox) -> str:
        field = self.style().subControlRect(
            QStyle.ComplexControl.CC_ComboBox, option,
            QStyle.SubControl.SC_ComboBoxEditField, self)
        return self.fontMetrics().elidedText(
            text, Qt.TextElideMode.ElideRight, field.width())

    def _update_tooltip(self) -> None:
        text = self.currentText()
        self.setToolTip("" if self._elided(text, self._option()) == text else text)

    def resizeEvent(self, event) -> None:
        super().resizeEvent(event)
        self._update_tooltip()

    def paintEvent(self, _event) -> None:
        """Elide rather than let the style cut the text off mid-glyph.

        `CE_ComboBoxLabel` *clips* to the edit field and draws no ellipsis, so
        the cap on its own would slice a device name in half with nothing to
        say it had. Drawn through `QStylePainter`, so the app stylesheet still
        owns every pixel of the frame and the arrow.
        """
        painter = QStylePainter(self)
        painter.setPen(self.palette().color(QPalette.ColorRole.Text))
        option = self._option()
        painter.drawComplexControl(QStyle.ComplexControl.CC_ComboBox, option)
        option.currentText = self._elided(option.currentText, option)
        painter.drawControl(QStyle.ControlElement.CE_ComboBoxLabel, option)


def _one_line_width(widget: QLabel) -> int:
    margins = widget.contentsMargins()
    text = QFontMetricsF(widget.font()).boundingRect(
        QRect(0, 0, 1 << 20, 1 << 20), widget.alignment(), widget.text())
    return (math.ceil(text.width()) + margins.left() + margins.right()
            + 2 * widget.margin())


class _HintRow(QHBoxLayout):
    def __init__(self, parent: QWidget, hint: QLabel,
                 combo: CappedCombo) -> None:
        super().__init__(parent)
        self._hint = hint
        self._combo = combo

    def setGeometry(self, rect: QRect) -> None:
        super().setGeometry(rect)
        combo, index = self._combo, self.indexOf(self._combo)
        if index < 0:
            return
        floor = self.itemAt(index).minimumSize().width()
        spare = self._hint.width() - _one_line_width(self._hint)
        width = max(floor, min(combo.sizeHint().width(), combo.width() + spare))
        if width != combo.maximumWidth():
            combo.setMaximumWidth(width)
            super().setGeometry(rect)


def row(t: dict, title: str, control: QWidget | None = None, *,
        desc: str = "", hint: str = "") -> QFrame:
    """One setting: title, optional subtitle, optional restart hint, control.

    The subtitle becomes the control's `accessibleDescription`, and a restart
    hint is appended to it — announced *before* the change, which is what a
    change-of-context warning has to do (§8.4).
    """
    frame = QFrame()
    frame.setObjectName("Row")
    hint_label = label(hint, "RowHint") if hint else None
    if hint_label is not None and isinstance(control, CappedCombo):
        layout: QHBoxLayout = _HintRow(frame, hint_label, control)
    else:
        layout = QHBoxLayout(frame)
    layout.setContentsMargins(int(t["row_pad_h"]), int(t["row_pad_v"]),
                              int(t["row_pad_h"]), int(t["row_pad_v"]))
    left = QVBoxLayout()
    left.setSpacing(2)
    title_label = label(title, "RowTitle", wrap=False)
    left.addWidget(title_label)
    if desc:
        left.addWidget(label(desc, "RowDesc"))
    if hint_label is not None:
        left.addWidget(hint_label)
    layout.addLayout(left, 1)
    layout.addSpacing(int(t["sp_3"]))
    if control is not None:
        if isinstance(control, QCheckBox) and not control.text():
            control.setProperty("captionedByRow", True)
        layout.addWidget(control, 0, Qt.AlignmentFlag.AlignVCenter)
        a11y.bind_label(title_label, control)
        description = " ".join(part for part in (desc, hint) if part)
        if description:
            a11y.describe(control, description)
    return frame


class _Card(QFrame):
    def __init__(self, rows: list[QWidget]) -> None:
        super().__init__()
        self.setObjectName("Card")
        layout = QVBoxLayout(self)
        layout.setContentsMargins(0, 4, 0, 4)
        layout.setSpacing(0)
        self._rows = rows
        self._separators: dict[QWidget, QFrame] = {}
        for i, child in enumerate(rows):
            if i:
                separator = QFrame()
                separator.setObjectName("RowSep")
                separator.setFixedHeight(1)
                layout.addWidget(separator)
                self._separators[child] = separator
            layout.addWidget(child)
            child.installEventFilter(self)
        self._show_separators_between_shown_rows()

    def _show_separators_between_shown_rows(self) -> None:
        row_above = False
        for child in self._rows:
            shown = not child.isHidden()
            separator = self._separators.get(child)
            if separator is not None:
                separator.setVisible(shown and row_above)
            row_above = row_above or shown

    def eventFilter(self, watched: QObject, event: QEvent) -> bool:
        if event.type() in (QEvent.Type.ShowToParent,
                            QEvent.Type.HideToParent):
            self._show_separators_between_shown_rows()
        return False


def card(rows: list[QWidget]) -> QFrame:
    """A rounded section card with hairline row separators.

    A separator belongs to the row beneath it and is hidden with it, so a
    card whose last row is hidden ends on its own border rather than on a
    stray hairline just above it.
    """
    return _Card(rows)


def plain_table(table: QTableView, *, fitted: tuple[int, ...] = (),
                stretched: int | None = None) -> None:
    """Dress a table the way every table in the app is dressed.

    Rows are divided by the stylesheet's hairline alone — with the grid on as
    well, every cell wore two lines. Under a contrast theme there is no
    stylesheet and so no hairline, and the grid stays on to do the dividing.
    That is decided when the table is built, like the rest of a window's
    tokens: a table already on screen keeps what it has until its window is
    next opened.

    Header captions sit left, over the text they name. `fitted` columns take
    the width of their content, so a timestamp is never elided to make room
    for nothing, and `stretched` takes whatever is left. No column is narrower
    than `COLUMN_MIN_WIDTH`, which is what keeps an empty table's headings
    from bunching up at its left edge.
    """
    table.setShowGrid(high_contrast_active())
    table.verticalHeader().setVisible(False)
    header = table.horizontalHeader()
    header.setDefaultAlignment(Qt.AlignmentFlag.AlignLeft
                               | Qt.AlignmentFlag.AlignVCenter)
    header.setHighlightSections(False)
    header.setMinimumSectionSize(COLUMN_MIN_WIDTH)
    for column in fitted:
        header.setSectionResizeMode(column,
                                    QHeaderView.ResizeMode.ResizeToContents)
    if stretched is not None:
        header.setSectionResizeMode(stretched, QHeaderView.ResizeMode.Stretch)


def link(text: str, on_click: Callable[[], None]) -> QPushButton:
    button = QPushButton(text)
    button.setObjectName("Link")
    button.clicked.connect(on_click)
    return button


class Notice(QFrame):
    """A persistent inline message with actions — never a modal.

    GLOSSARY.md's "toast, never a prompt" holds throughout: the unreadable
    config, the malformed vocabulary file and the divergence line are all
    inline error states with actions rather than dialogs.

    `kind` is the stylesheet name it wears. The default is a rounded box that
    sits among a pane's cards; `WINDOW_BANNER` is the full-width strip for a
    notice about the whole window, whose text starts at the page's own gutter.
    """

    def __init__(self, t: dict, text: str, actions: list[tuple[str, Callable]],
                 kind: str = "Banner") -> None:
        super().__init__()
        self.setObjectName(kind)
        layout = QHBoxLayout(self)
        gutter = int(t["sp_6"] if kind == WINDOW_BANNER else t["sp_3"])
        layout.setContentsMargins(gutter, int(t["sp_2"]),
                                  gutter, int(t["sp_2"]))
        layout.setSpacing(int(t["sp_3"]))
        self.message = label(text, "RowDesc")
        layout.addWidget(self.message, 1)
        for caption, handler in actions:
            layout.addWidget(link(caption, handler))

    def set_text(self, text: str) -> None:
        self.message.setText(text)


class UndoStrip(QFrame):
    """The visible face of Ctrl+Z, not the only way back (§8.3).

    A strip that disappears on a timer is unusable if reaching it costs
    several Tab presses, so the shortcut is the real mechanism and this is
    what makes it discoverable. It fires an Alert when it appears and **never
    takes focus**.
    """

    def __init__(self, t: dict) -> None:
        super().__init__()
        self.setObjectName("Undo")
        self._undo: Callable[[], None] | None = None
        layout = QHBoxLayout(self)
        layout.setContentsMargins(int(t["sp_3"]), int(t["sp_2"]),
                                  int(t["sp_3"]), int(t["sp_2"]))
        self.message = label("", "RowDesc")
        layout.addWidget(self.message, 1)
        self.button = link("Undo", self._fire)
        layout.addWidget(self.button)
        self.setVisible(False)

    def offer(self, text: str, undo: Callable[[], None]) -> None:
        self._undo = undo
        self.message.setText(text)
        self.setVisible(True)
        a11y.announce(self.message, text)

    def dismiss(self) -> None:
        self._undo = None
        self.setVisible(False)

    def undo(self) -> None:
        """What Ctrl+Z and the strip's own button both call."""
        self._fire()

    def _fire(self) -> None:
        undo, self._undo = self._undo, None
        self.setVisible(False)
        if undo is not None:
            undo()


def bind_table_keys(pane: QWidget, table: QWidget, remove: Callable[[], None],
                    undo: UndoStrip) -> None:
    """Stock table semantics plus Delete and a real Ctrl+Z (§8.3).

    The Undo strip is the *visible face* of the shortcut rather than the only
    way back: a strip that disappears on a timer is unusable if reaching it
    costs several Tab presses.
    """
    delete = QShortcut(QKeySequence(Qt.Key.Key_Delete), table)
    delete.setContext(Qt.ShortcutContext.WidgetShortcut)
    delete.activated.connect(remove)

    undo_shortcut = QShortcut(QKeySequence.StandardKey.Undo, pane)
    undo_shortcut.setContext(Qt.ShortcutContext.WidgetWithChildrenShortcut)
    undo_shortcut.activated.connect(undo.undo)
