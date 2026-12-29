#include "dialogs.h"
#include "ask.h"
#include "fields.h"
#include <QCheckBox>
#include <QComboBox>
#include <QDir>
#include <QFileInfo>
#include <QFormLayout>
#include <QHeaderView>
#include <QKeySequenceEdit>
#include <QLabel>
#include <QListWidget>
#include <QPainter>
#include <QTableWidget>
#include <QToolButton>

const QList<Command> commands {
    { "new", "&New", "Ctrl+N", false },
    { "open", "&Open", "Ctrl+O", false },
    { "save", "&Save", "Ctrl+S", false },
    { "save-as", "Save &As", "Ctrl+Shift+S", false },
    { "create", "Create &Patch", "F9", false },
    { "simulate", "Si&mulate on a folder...", "Ctrl+F9", false },
    { "quit", "E&xit", "Ctrl+Q", false },
    { "preferences", "Preferences...", "Ctrl+,", false },
    { "undo", "Undo", "Ctrl+Z", false },
    { "redo", "Redo", "Ctrl+Y", false },
    { "edit", "Edit", "Return", true },
    { "remove", "Remove", "Del", true },
    { "copy", "Copy", "Ctrl+C", true },
    { "paste", "Paste", "Ctrl+V", true },
    { "up", "Move item UP", "Alt+Up", true },
    { "down", "Move item DOWN", "Alt+Down", true },
};

QKeySequence shortcut(Studio& s, const Command& c)
{
    const QJsonValue v = s.setting("keys")[QLatin1String(c.id)];
    QString text = v.isString() ? v.toString() : c.keys;
    // Noms écrits par les versions 0.5 et avant.
    static const std::pair<const char*, const char*> old[] = { { "Comma", "," }, { "Period", "." }, { "Minus", "-" }, { "Plus", "+" },
        { "Equals", "=" }, { "Semicolon", ";" }, { "Colon", ":" }, { "Slash", "/" }, { "Backslash", "\\" }, { "Quote", "'" },
        { "Enter", "Return" }, { "Delete", "Del" }, { "Insert", "Ins" }, { "PageUp", "PgUp" }, { "PageDown", "PgDown" } };
    for (const auto& [from, to] : old)
        if (text == from || text.endsWith(QString("+") + from))
            text = text.chopped(qstrlen(from)) + to;
    return QKeySequence(text, QKeySequence::PortableText);
}

namespace dialogs {
Choice welcome(QWidget* window, Studio& s)
{
    QDialog d(window);
    d.setObjectName("welcome");
    d.setWindowTitle(T("Welcome"));
    d.setMinimumWidth(700);
    Choice chosen;
    const auto go = [&](Choice c) {
        chosen = std::move(c);
        d.accept();
    };
    auto* all = new QVBoxLayout(&d);
    auto* title = new QLabel("Rustine");
    QFont big = title->font();
    big.setPointSizeF(big.pointSizeF() * 2);
    big.setBold(true);
    title->setFont(big);
    all->addWidget(title);
    auto* both = new QHBoxLayout;
    all->addLayout(both);
    auto *left = new QVBoxLayout, *right = new QVBoxLayout;
    both->addLayout(left, 1);
    both->addLayout(right, 1);
    left->addWidget(new QLabel(T("Recent projects")));
    auto* recent = new QListWidget;
    for (const QJsonValue v : s.setting("recent").toArray())
        if (QFileInfo::exists(v.toString())) {
            auto* i = new QListWidgetItem(QFileInfo(v.toString()).fileName(), recent);
            i->setToolTip(QDir::toNativeSeparators(v.toString()));
            i->setData(Qt::UserRole, v.toString());
        }
    if (!recent->count())
        (new QListWidgetItem(T("(empty)"), recent))->setFlags(Qt::NoItemFlags);
    left->addWidget(recent);
    const auto open = [&](QListWidgetItem* i) {
        if (i->flags() & Qt::ItemIsEnabled)
            go({ Choice::Recent, i->data(Qt::UserRole).toString(), 0 });
    };
    QObject::connect(recent, &QListWidget::itemClicked, &d, open);
    QObject::connect(recent, &QListWidget::itemActivated, &d, open);
    right->addWidget(new QLabel(T("New from template")));
    auto* grid = new QGridLayout;
    right->addLayout(grid);
    const QJsonArray names = s.fixed()["presets"].toArray();
    const double ratio = window->devicePixelRatioF();
    for (int i = 0; i < names.size(); i++) {
        auto* b = new QToolButton;
        b->setText(names[i].toString());
        b->setToolButtonStyle(Qt::ToolButtonTextUnderIcon);
        b->setAutoRaise(true);
        b->setCursor(Qt::PointingHandCursor);
        b->setIconSize({ 104, 88 });
        QImage image = s.image("preset", { { "index", i }, { "time", 1 }, { "w", int(104 * ratio) }, { "h", int(88 * ratio) } });
        image.setDevicePixelRatio(ratio);
        b->setIcon(QPixmap::fromImage(image));
        QObject::connect(b, &QToolButton::clicked, &d, [&, i] { go({ Choice::Template, { }, i }); });
        grid->addWidget(b, i / 3, i % 3);
    }
    auto* line = new QHBoxLayout;
    all->addLayout(line);
    auto* startup = new QCheckBox(T("Show at startup"));
    startup->setChecked(s.setting("welcome").toBool());
    QObject::connect(startup, &QCheckBox::toggled, &d, [&](bool on) { s.set("welcome", on); });
    line->addWidget(startup);
    line->addStretch();
    auto *file = new QPushButton(T("Open Project")), *close = new QPushButton(T("Close"));
    QObject::connect(file, &QPushButton::clicked, &d, [&] { go({ Choice::Open, { }, 0 }); });
    QObject::connect(close, &QPushButton::clicked, &d, &QDialog::reject);
    line->addWidget(file);
    line->addWidget(close);
    close->setDefault(true);
    close->setFocus();
    d.exec();
    return chosen;
}

void preferences(QWidget* window, Studio& s)
{
    Form f(s, window, T("Preferences"), s.get("settings"));
    f.body->addWidget(new QLabel(T("default info of new projects")));
    auto* rows = f.rows();
    rows->addRow(T("Author"), f.line("author"));
    rows->addRow("URL", f.line("url"));
    rows->addRow(T("Language"), f.combo("french", { { false, "English" }, { true, "Français" } }));
    if (!f.exec())
        return;
    const QJsonObject v = f.value();
    for (const char* key : { "author", "url", "french" })
        s.set(key, v[key]);
}

bool shortcuts(QWidget* window, Studio& s)
{
    Form f(s, window, T("Keyboard shortcuts..."), { }, 460);
    auto* grid = new QGridLayout;
    f.body->addLayout(grid);
    QList<QKeySequenceEdit*> fields;
    for (const Command& c : commands) {
        const int r = int(fields.size());
        auto* e = new QKeySequenceEdit(shortcut(s, c));
        e->setObjectName(QString("key-") + c.id);
#if QT_VERSION >= QT_VERSION_CHECK(6, 5, 0)
        e->setMaximumSequenceLength(1);
#endif
        auto* none = new QToolButton;
        none->setText("✖");
        none->setToolTip(T("no shortcut"));
        QObject::connect(none, &QToolButton::clicked, e, &QKeySequenceEdit::clear);
        grid->addWidget(new QLabel(T(c.name).remove('&')), r, 0);
        grid->addWidget(e, r, 1);
        grid->addWidget(none, r, 2);
        fields << e;
    }
    f.body->addWidget(f.button("Reset shortcuts",
                          [&] {
                              for (int i = 0; i < fields.size(); i++)
                                  fields[i]->setKeySequence(QKeySequence(commands[i].keys, QKeySequence::PortableText));
                          }),
        0, Qt::AlignLeft);
    f.accepting = [&] {
        for (int i = 0; i < fields.size(); i++)
            for (int k = 0; k < i; k++)
                if (!fields[i]->keySequence().isEmpty() && fields[i]->keySequence() == fields[k]->keySequence()) {
                    ask::alert(&f, T("Shortcut already used."));
                    return false;
                }
        return true;
    };
    if (!f.exec())
        return false;
    QJsonObject keys;
    for (int i = 0; i < fields.size(); i++)
        if (fields[i]->keySequence() != QKeySequence(commands[i].keys, QKeySequence::PortableText))
            keys[commands[i].id] = fields[i]->keySequence().toString(QKeySequence::PortableText);
    s.set("keys", keys);
    return true;
}

void about(QWidget* window, Studio& s)
{
    QDialog d(window);
    d.setWindowTitle(T("About"));
    auto* all = new QVBoxLayout(&d);
    const auto line = [&](const QString& text) {
        auto* l = new QLabel(text);
        l->setAlignment(Qt::AlignCenter);
        all->addWidget(l);
        return l;
    };
    const double ratio = window->devicePixelRatioF();
    QPixmap logo = QPixmap(":/logo.png").scaled(QSize(420, 150) * ratio, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    logo.setDevicePixelRatio(ratio);
    line({ })->setPixmap(logo);
    line("<h2>Rustine " + s.fixed()["version"].toString() + "</h2>");
    line(T("An old-school patcher for Linux and Windows."));
    line(T("Based on the ideas of diablo2oo2's Universal Patcher 2."));
    line(T("Libraries:") + QString(" Qt %1, fancy-regex, iced-x86, tiny-skia").arg(qVersion()));
    line(T("Free software, GNU GPL version 3"));
    auto* close = new QPushButton(T("Close"));
    QObject::connect(close, &QPushButton::clicked, &d, &QDialog::accept);
    all->addWidget(close, 0, Qt::AlignCenter);
    d.exec();
}

QString versions(QWidget* window, Studio& s)
{
    const QJsonArray all = s.call("versions").toArray();
    if (all.isEmpty()) {
        ask::alert(window, T("No previous version for this project."));
        return { };
    }
    Form f(s, window, T("Project versions..."), { }, 440, "&OK");
    f.body->addWidget(new QLabel(T("Restore in the editor (undo available)")));
    auto* table = new QTableWidget(int(all.size()), 2);
    table->setHorizontalHeaderLabels({ T("Date"), T("Filesize") });
    table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
    table->verticalHeader()->hide();
    table->setSelectionBehavior(QAbstractItemView::SelectRows);
    table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    for (int i = 0; i < all.size(); i++) {
        table->setItem(i, 0, new QTableWidgetItem(all[i]["date"].toString()));
        table->setItem(i, 1, new QTableWidgetItem(QString("%1 KB").arg(all[i]["kb"].toInt())));
    }
    table->selectRow(0);
    QObject::connect(table, &QTableWidget::cellDoubleClicked, &f, &Form::accept);
    f.body->addWidget(table);
    f.accepting = [&] { return row(table) >= 0; };
    return f.exec() ? all[row(table)]["path"].toString() : QString();
}
}
