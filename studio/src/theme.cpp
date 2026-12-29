#include "theme.h"
#include <QApplication>
#include <QPalette>
#include <QStyleFactory>

namespace theme {
static const Colors dark { 0x1E2027, 0x15171C, 0x24262E, 0x2F333D, 0x3A3E4A, 0xDADDE5, 0x8E93A1, 0x2FA8C8, 0x0C0E12, 0x24505F };
static const Colors bright { 0xEEF3F8, 0xFFFFFF, 0xE3EBF3, 0xD6E1EC, 0xAFC1D2, 0x152B40, 0x52677B, 0x126085, 0xFFFFFF, 0xA9D3E6 };
static bool light = false;

const Colors& colors() { return light ? bright : dark; }
bool isLight() { return light; }
QColor bad() { return light ? 0xB3261E : 0xF0706A; }
QColor warning() { return light ? 0x8A5A00 : 0xE8B339; }
QColor good() { return light ? 0x1F7A3A : 0x46AA5A; }

void apply(bool on)
{
    light = on;
    const Colors& c = colors();
    QPalette p;
    p.setColor(QPalette::Window, c.window);
    p.setColor(QPalette::WindowText, c.text);
    p.setColor(QPalette::Base, c.base);
    p.setColor(QPalette::AlternateBase, c.faint);
    p.setColor(QPalette::Text, c.text);
    p.setColor(QPalette::Button, c.raised);
    p.setColor(QPalette::ButtonText, c.text);
    p.setColor(QPalette::BrightText, Qt::white);
    p.setColor(QPalette::ToolTipBase, c.faint);
    p.setColor(QPalette::ToolTipText, c.text);
    p.setColor(QPalette::PlaceholderText, c.weak);
    p.setColor(QPalette::Highlight, c.accent);
    p.setColor(QPalette::HighlightedText, c.onAccent);
#if QT_VERSION >= QT_VERSION_CHECK(6, 6, 0)
    p.setColor(QPalette::Accent, c.accent);
#endif
    p.setColor(QPalette::Link, c.accent);
    p.setColor(QPalette::Mid, c.line);
    QColor off = c.text;
    off.setAlphaF(0.4F);
    for (auto role : { QPalette::WindowText, QPalette::Text, QPalette::ButtonText })
        p.setColor(QPalette::Disabled, role, off);
    p.setColor(QPalette::Disabled, QPalette::Highlight, c.line);

    qApp->setStyle(QStyleFactory::create("Fusion"));
    qApp->setPalette(p);
    // Le reste vient de Fusion ; ici, seulement ce qu'il ne propose pas.
    qApp->setStyleSheet(QString(R"(
        QGroupBox { border: 1px solid %1; border-radius: 5px; margin-top: 9px; padding-top: 5px; }
        QGroupBox::title { subcontrol-origin: margin; left: 9px; padding: 0 4px; color: %2; }
        QToolBar { border: none; border-bottom: 1px solid %1; padding: 5px; spacing: 6px; }
        QToolBar QToolButton { background: %3; border: 1px solid %1; border-radius: 5px; padding: 4px 9px; }
        QToolBar QToolButton:hover { border-color: %4; }
        QToolBar QToolButton:pressed { background: %6; }
        QDockWidget::title { padding: 6px 9px; background: %8; }
        QMainWindow::separator { background: %1; width: 1px; height: 1px; }
        QMainWindow::separator:hover { background: %4; }
        QScrollArea { border: none; }
        QPushButton { background: %3; border: 1px solid %1; border-radius: 5px; padding: 5px 10px; }
        QPushButton:hover, QPushButton:focus { border-color: %4; }
        QPushButton:pressed, QPushButton:checked { background: %6; }
        QPushButton:disabled { color: %2; background: %8; }
        QPushButton#primary { background: %4; color: %5; border: none; border-radius: 5px; padding: 7px 22px; }
        QPushButton#primary:hover { background: %7; }
        QLineEdit, QPlainTextEdit { background: %9; border: 1px solid %1; border-radius: 4px; padding: 4px; }
        QLineEdit:focus, QPlainTextEdit:focus { border-color: %4; }
        QAbstractSpinBox QLineEdit { border: none; padding: 0; }
        QCheckBox { spacing: 7px; }
        QCheckBox::indicator { width: 14px; height: 14px; border: 1px solid %2; border-radius: 3px; background: %9; }
        QCheckBox::indicator:hover { border-color: %4; }
        QCheckBox::indicator:checked { background: %4; border-color: %4; image: url(:/tick.svg); }
        QCheckBox::indicator:disabled { border-color: %1; }
        QScrollBar:vertical { width: 10px; background: transparent; }
        QScrollBar:horizontal { height: 10px; background: transparent; }
        QScrollBar::handle { background: %1; border-radius: 3px; margin: 2px; min-height: 30px; min-width: 30px; }
        QScrollBar::handle:hover { background: %2; }
        QScrollBar::add-line, QScrollBar::sub-line, QScrollBar::add-page, QScrollBar::sub-page { background: none; border: none; width: 0; height: 0; }
        QListWidget, QTableView { border: 1px solid %1; border-radius: 3px; }
        QHeaderView::section { background: %8; border: none; border-right: 1px solid %1; border-bottom: 1px solid %1; padding: 3px 6px; }
        QPushButton#color { text-align: left; padding: 4px 7px; }
    )")
            .arg(c.line.name(), c.weak.name(), c.raised.name(), c.accent.name(), c.onAccent.name(), c.selected.name(),
                c.accent.lighter(115).name(), c.faint.name(), c.base.name()));
}
}
