#include "tools.h"
#include "ask.h"
#include "fields.h"
#include <QCheckBox>
#include <QClipboard>
#include <QFileInfo>
#include <QFontDatabase>
#include <QFormLayout>
#include <QGuiApplication>
#include <QHeaderView>
#include <QLabel>
#include <QSpinBox>
#include <QTableWidget>

namespace tools {
QString textToHex(QWidget* window, Studio& s)
{
    Form f(s, window, T("String2Hex"), { }, 520, "&EXIT (and copy to clipboard)");
    auto* rows = f.rows();
    auto *text = f.line("text"), *shown = new QLineEdit;
    shown->setReadOnly(true);
    shown->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
    rows->addRow(T("String"), text);
    rows->addRow(T("HexPattern"), shown);
    auto* unicode = f.check("unicode", "Unicode", "UTF-16, used by most Windows programs.\nUnchecked: UTF-8.");
    rows->addRow(unicode);
    const auto follow = [&] { shown->setText(s.get("hex", f.value())["text"].toString()); };
    QObject::connect(text, &QLineEdit::textChanged, &f, follow);
    QObject::connect(unicode, &QCheckBox::toggled, &f, follow);
    if (!f.exec())
        return { };
    QGuiApplication::clipboard()->setText(shown->text());
    return shown->text();
}

void occurrences(QWidget* window, Studio& s, const QString& pattern, const QString& file)
{
    const QString last = file.isEmpty() ? s.setting("occurrence_file").toString() : file;
    Form f(s, window, T("Check Pattern Occurence"), { { "pattern", pattern } }, 700, "&Exit");
    auto* rows = f.rows();
    rows->addRow(T("Search Pattern"), f.pattern("pattern"));
    auto* where = new FileField(s, false, last);
    rows->addRow(T("File"), where);
    auto* table = new QTableWidget(0, 4);
    table->setHorizontalHeaderLabels({ "#", T("RAW Offset"), "VA", T("Bytes") });
    table->horizontalHeader()->setStretchLastSection(true);
    table->verticalHeader()->hide();
    table->setSelectionBehavior(QAbstractItemView::SelectRows);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setMinimumHeight(280);
    auto* status = new QLabel;
    status->setObjectName("status");
    const auto search = [&] {
        table->setRowCount(0);
        QJsonObject r;
        if (!s.ask(&f, "occurrences", { { "pattern", f.value()["pattern"] }, { "file", where->text() } }, r))
            return;
        const QJsonArray all = r["rows"].toArray();
        table->setRowCount(int(all.size()));
        for (int i = 0; i < all.size(); i++) {
            table->setItem(i, 0, new QTableWidgetItem(QString::number(i + 1)));
            for (int c = 0; c < 3; c++)
                table->setItem(i, c + 1, new QTableWidgetItem(all[i].toArray().at(c).toString()));
        }
        table->resizeColumnsToContents();
        status->setText(r["status"].toString());
    };
    f.body->addWidget(f.button("&CHECK", search), 0, Qt::AlignLeft);
    f.body->addWidget(table, 1);
    auto* line = new QHBoxLayout;
    f.body->addLayout(line);
    line->addWidget(status);
    line->addWidget(note("double click: copy the VA"), 1);
    QObject::connect(table, &QTableWidget::cellDoubleClicked, &f, [&](int r) {
        const QString va = table->item(r, 2)->text();
        QGuiApplication::clipboard()->setText(va.isEmpty() ? table->item(r, 1)->text() : va);
    });
    if (!pattern.isEmpty() && QFileInfo(last).isFile())
        QMetaObject::invokeMethod(&f, search, Qt::QueuedConnection);
    f.exec();
}

bool comparePatterns(QWidget* window, Studio& s, QJsonObject& result)
{
    Form f(s, window, T("Search and Replace - Compare Module"), s.get("settings"), 700, "Co&mpare");
    auto* files = f.rows(f.group("Compare Files"));
    auto *original = new FileField(s, false), *patched = new FileField(s, false);
    original->edit->setObjectName("original");
    patched->edit->setObjectName("patched");
    files->addRow(T("Original File:"), original);
    files->addRow(T("Patched File:"), patched);
    auto* options = f.group("Options");
    auto* rules = f.check("compare_rules", "use x86 assembler wildcard-rules [only for PE and ELF files]",
        "use this option only if you patched ONLY assembler code!");
    options->addWidget(rules);
    for (auto* c : { f.check("compare_memory", "instructions with memory addresses"), f.check("compare_calls", "calls and long jumps"),
             f.check("compare_conditional", "long conditional jumps") }) {
        options->addWidget(c);
        c->setEnabled(rules->isChecked());
        QObject::connect(rules, &QCheckBox::toggled, c, &QWidget::setEnabled);
    }
    f.rows(options)->addRow(T("minimum pattern length"), f.spin("compare_length", 4, 256));
    f.accepting = [&] {
        const QJsonObject v = f.value();
        QJsonObject kept;
        for (const char* key : { "compare_rules", "compare_memory", "compare_calls", "compare_conditional", "compare_length" })
            kept[key] = v[key];
        s.call("settings/set", kept);
        return s.ask(&f, "compare/patterns", { { "original", original->text() }, { "patched", patched->text() } }, result);
    };
    if (!f.exec())
        return false;
    ask::alert(window, result["note"].toString());
    return true;
}

bool compareLoader(QWidget* window, Studio& s, QJsonObject& result)
{
    Form f(s, window, T("Compare Files"), { }, 520, "&OK");
    auto* rows = f.rows();
    auto *original = new FileField(s, false), *patched = new FileField(s, false);
    original->edit->setObjectName("original");
    patched->edit->setObjectName("patched");
    rows->addRow(T("Original File:"), original);
    rows->addRow(T("Patched File:"), patched);
    rows->addRow(T("Library"), f.line("library", T("the program itself")));
    f.accepting = [&] {
        if (!s.ask(&f, "compare/loader",
                { { "original", original->text() }, { "patched", patched->text() }, { "library", f.value()["library"] } }, result))
            return false;
        if (!result["note"].toString().isEmpty())
            ask::alert(&f, result["note"].toString());
        return !result["entries"].toArray().isEmpty();
    };
    return f.exec();
}

bool importHex(QWidget* window, Studio& s)
{
    Form f(s, window, T("Import Hexpattern"), { }, 640, "&Import");
    auto* rows = f.rows();
    rows->addRow(T("Old Hexpattern"), f.pattern("old"));
    rows->addRow(T("New Hexpattern"), f.pattern("new"));
    rows->addRow(T("Offset"), f.hex("offset", true));
    QJsonObject r;
    f.accepting = [&] { return s.ask(&f, "offsets/import", f.value(), r); };
    return f.exec();
}
}
