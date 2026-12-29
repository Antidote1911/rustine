// Un formulaire par sorte de module. Les contrôles se font en Rust : crates/rustine/src/forms.rs.
#include "forms.h"
#include "ask.h"
#include "fields.h"
#include "tools.h"
#include <QAbstractTableModel>
#include <QCheckBox>
#include <QComboBox>
#include <QDir>
#include <QFileInfo>
#include <QFormLayout>
#include <QHeaderView>
#include <QLabel>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QRadioButton>
#include <QSpinBox>
#include <QTableView>
#include <QTableWidget>

static const char* const REG64 = "Unchecked: the 32 bit view of the registry (WOW6432Node), used by 32 bit programs.";
static const char* const SINGLE = "Single-Wildcard-Mode -> '?'";
static const char* const MULTI = "Multi-Wildcard-Mode -> '*'";
static const char* const KEY_HINT = "HKEY_LOCAL_MACHINE\\SOFTWARE\\AnySoftware";
static const char* const FILL_ALL = "Please fill all fields with data!";

enum Destination { Path, Patcher, Target, Known, Variable, Ask };

static QCheckBox* bits64(Form& f) { return f.check("reg64", "64 Bit Registry", REG64); }

static void tip(QFormLayout* rows, QWidget* w, const QString& text)
{
    w->setToolTip(text);
    if (QWidget* l = rows->labelForField(w))
        l->setToolTip(text);
}

static QStringList names(const QJsonValue& v)
{
    QStringList all;
    for (const auto& n : v.toArray())
        all << T(n.toString().toUtf8());
    return all;
}

static QComboBox* knownFolder(Form& f, const char* key)
{
    auto* c = f.combo(key, numbered(names(f.studio.fixed()["folders"])));
    const auto show = [c, places = f.studio.fixed()["places"].toArray()] {
        const QJsonArray p = places[c->currentIndex()].toArray();
        c->setToolTip(QString("Windows: %1\nLinux: %2").arg(p.at(0).toString(), p.at(1).toString()));
    };
    QObject::connect(c, &QComboBox::currentIndexChanged, c, show);
    show();
    return c;
}

static FileField* target(Form& f, const char* key = "target")
{
    auto* e = new FileField(f.studio, true, f.data[key].toString());
    e->edit->setObjectName(key);
    f.onSave([=](QJsonObject& o) { o[key] = e->text(); });
    return e;
}

// Un élément de tableau, contrôlé par Rust avant d'être gardé.
static bool editEntry(Form& f, const char* kind, QJsonObject& entry)
{
    QJsonObject kept;
    f.accepting = [&] { return f.studio.ask(&f, "entry/check", { { "kind", kind }, { "entry", f.value() } }, kept); };
    if (!f.exec())
        return false;
    entry = kept;
    return true;
}

static ListEditor* list(Form& f, const QJsonObject& fresh, const QStringList& columns, ListEditor::Text text, ListEditor::Edit edit)
{
    auto* l = new ListEditor(f.data["entries"].toArray(), fresh, columns, std::move(text), std::move(edit));
    f.onSave([=](QJsonObject& o) { o["entries"] = l->rows(); });
    return l;
}

// ---------------------------------------------------------------- texte

static const char* const textModes[] = { "replace", "insert before", "insert after", "delete" };

static bool textEntry(Form& parent, QJsonObject& e)
{
    Form f(parent.studio, &parent, T("Edit Text-Patch"), e, 660);
    f.group("Find Text")->addWidget(f.area("find", 5));
    f.group("Replace Text")->addWidget(f.area("replace", 5));
    auto* both = new QHBoxLayout;
    f.body->addLayout(both);
    auto *left = new QVBoxLayout, *right = new QVBoxLayout;
    both->addLayout(left);
    both->addLayout(right);
    auto* options = f.group("Search Options", left);
    options->addWidget(f.check("wholeWord", "match whole word only"));
    options->addWidget(f.check("caseSensitive", "case sensitive"));
    options->addWidget(f.check("findEnv", "resolve environment variables"));
    auto *single = f.check("singleWildcard", SINGLE), *multi = f.check("multiWildcard", MULTI);
    options->addWidget(single);
    options->addWidget(multi);
    auto* regex = f.check("regex", "Regular Expression", "In the replace text, $1 or ${1} is the first group and $0 the whole match.");
    options->addWidget(regex);
    for (auto* c : { single, multi }) {
        c->setDisabled(regex->isChecked());
        QObject::connect(regex, &QCheckBox::toggled, c, &QWidget::setDisabled);
    }
    auto* what = f.group("Replace/Insert Options", right);
    f.radio("mode", { { 0, T(textModes[0]) }, { 1, T(textModes[1]) }, { 2, T(textModes[2]) }, { 3, T(textModes[3]) } }, what);
    what->addWidget(f.check("userInput", "user input", "The patcher asks the user for the text.\n'Replace Text' is then the question."));
    what->addWidget(f.check("replaceEnv", "resolve environment variables"));
    left->addStretch();
    right->addStretch();
    return editEntry(f, "textPatch", e);
}

static void textPatch(Form& f)
{
    auto* file = target(f);
    f.group("Target File")->addWidget(file);
    const auto text = [](const QJsonObject& e, int c) {
        if (c < 2)
            return e[c ? "replace" : "find"].toString();
        QStringList o { T(textModes[e["mode"].toInt() & 3]) };
        if (e["regex"].toBool())
            o << T("regex");
        if (e["userInput"].toBool())
            o << T("user input");
        if (e["wholeWord"].toBool())
            o << T("whole word");
        if (!e["caseSensitive"].toBool())
            o << T("ignore case");
        return o.join(", ");
    };
    auto* all = list(f, { { "caseSensitive", true }, { "mode", 0 } }, { T("Find Text"), T("Replace Text"), T("options") }, text,
        [&f](QJsonObject& e) { return textEntry(f, e); });
    f.body->addWidget(all, 1);
    f.body->addWidget(f.check("tryUsed", "try patching &used file"));
    f.body->addWidget(f.check("keepTime", "keep original file time"));
    f.body->addWidget(f.button("check &occurrence",
                          [=, &f] {
                              const QString p = file->last.isEmpty() ? ask::open(&f, f.studio, "files", T("Open")) : file->last;
                              QJsonObject r;
                              if (!p.isEmpty() && f.studio.ask(&f, "text/try", { { "file", p }, { "entries", all->rows() } }, r))
                                  ask::alert(&f, r["text"].toString());
                          }),
        0, Qt::AlignLeft);
}

// ---------------------------------------------------------------- registre

static void registryPatch(Form& f)
{
    auto* text = f.area("text", 20);
    text->setToolTip(T("\"Username\"=\"$Please enter your username$\"  asks the user for a value."));
    f.body->addWidget(text, 1);
    auto* line = new QHBoxLayout;
    f.body->addLayout(line);
    line->addWidget(f.check("resolveEnv", "Resolve Environment Variables"));
    line->addWidget(bits64(f));
    line->addStretch();
    line->addWidget(f.button("&Import", [=, &f] {
        const QString p = ask::open(&f, f.studio, "files", T("import a *.reg file"), T("Registry (*.reg);;All files (*)"));
        QJsonObject r;
        if (!p.isEmpty() && f.studio.ask(&f, "text/read", { { "path", p } }, r))
            text->setPlainText(r["text"].toString());
    }));
}

static bool pathEntry(Form& parent, QJsonObject& e)
{
    Form f(parent.studio, &parent, T("Edit Registry Value Data"), e, 660);
    auto* rows = f.rows();
    auto *variable = f.line("variable"), *value = f.line("value");
    rows->addRow(T("Environment Variable Name"), variable);
    rows->addRow(T("Registry Key"), f.line("key", KEY_HINT));
    rows->addRow(T("Name of Registry Value"), value);
    tip(rows, variable, T("enter here the name of your custom environment variable"));
    tip(rows, value, T("enter here the name of the value.\nenter nothing to read the default value."));
    rows->addRow(f.check("trim", "Trim to path", "Received path will be trimmed\nC:\\Folder\\File.exe  ->  C:\\Folder"));
    return editEntry(f, "registryPaths", e);
}

static void registryPaths(Form& f)
{
    const auto text = [](const QJsonObject& e, int c) {
        static const char* const keys[] = { "variable", "key", "value" };
        return c < 3 ? e[keys[c]].toString() : e["trim"].toBool() ? T("yes") : QString();
    };
    f.body->addWidget(list(f, { }, { T("Environment Variable Name"), T("Registry Key"), T("Registry Value"), T("Trim To Path") }, text,
                          [&f](QJsonObject& e) { return pathEntry(f, e); }),
        1);
    f.body->addWidget(bits64(f));
}

static void registryCheck(Form& f)
{
    enum Query { KeyExists, KeyMissing, ValueExists, ValueMissing, Equals, Differs, Regex };
    auto* path = f.rows(f.group("Path and Value"));
    path->addRow(T("Path"), f.line("key", KEY_HINT));
    auto* value = f.line("value");
    auto* type = f.combo("type",
        { { 4294967295.0, T("any") }, { 1, "REG_SZ" }, { 2, "REG_EXPAND_SZ" }, { 3, "REG_BINARY" }, { 4, "REG_DWORD" },
            { 7, "REG_MULTI_SZ" }, { 11, "REG_QWORD" } });
    path->addRow(T("Value Name"), value);
    path->addRow(T("Type"), type);
    auto* how = f.group("Query Options");
    auto* query = f.combo("query",
        numbered({ T("key exists"), T("key does not exist"), T("value exists"), T("value does not exist"), T("value is equal to"),
            T("value is not equal to"), T("value matches regex") }));
    how->addWidget(query);
    auto* expected = f.line("expected");
    auto *single = f.check("singleWildcard", SINGLE), *multi = f.check("multiWildcard", MULTI),
         *sensitive = f.check("caseSensitive", "case sensitive");
    for (QWidget* w : QWidgetList { expected, single, multi, sensitive })
        how->addWidget(w);
    const auto follow = [=] {
        const int q = query->currentIndex();
        const bool equal = q == Equals || q == Differs;
        value->setEnabled(q > KeyMissing);
        type->setEnabled(q > KeyMissing);
        single->setEnabled(equal);
        multi->setEnabled(equal);
        expected->setEnabled(q >= Equals);
        sensitive->setEnabled(q >= Equals);
    };
    QObject::connect(query, &QComboBox::currentIndexChanged, &f, follow);
    follow();
    f.body->addWidget(bits64(f));
}

// ---------------------------------------------------------------- fichiers

static void fileCheck(Form& f)
{
    auto* file = target(f);
    f.group("File")->addWidget(file);
    auto* grid = new QGridLayout;
    f.group("Query Options")->addLayout(grid);
    auto* exists = new QCheckBox(T("File Exist")); // condition de toutes les autres
    exists->setChecked(true);
    exists->setEnabled(false);
    grid->addWidget(exists, 0, 0);
    grid->addWidget(f.check("writable", "Write Access"), 1, 0);
    const auto line = [&](const char* on, const char* name, QWidget* field) {
        auto* c = f.check(on, name);
        const int r = grid->rowCount();
        grid->addWidget(c, r, 0);
        grid->addWidget(field, r, 1);
        field->setEnabled(c->isChecked());
        QObject::connect(c, &QCheckBox::toggled, field, &QWidget::setEnabled);
        return c;
    };
    auto *size = f.hex("size", false), *crc = f.hex("crc", false, true), *md5 = f.line("md5");
    line("checkSize", "Filesize", size);
    line("checkCrc", "CRC32", crc);
    line("checkMd5", "MD5", md5);
    QLineEdit* pattern = nullptr;
    QWidget* both = f.pattern("pattern", &pattern);
    auto* signature = line("checkPattern", "Bytepattern Signature", both);
    line("atOffset", "At Offset", f.hex("offset", true));
    grid->setColumnStretch(1, 1);
    auto* buttons = new QHBoxLayout;
    grid->addLayout(buttons, grid->rowCount(), 0, 1, 2);
    buttons->addWidget(f.button("Text to Hex", [=, &f] {
        const QString t = tools::textToHex(&f, f.studio);
        if (!t.isEmpty()) {
            pattern->setText(t);
            signature->setChecked(true);
        }
    }));
    buttons->addWidget(f.button("check &occurrence", [=, &f] { tools::occurrences(&f, f.studio, pattern->text(), file->last); }));
    buttons->addStretch();
    QObject::connect(file, &FileField::picked, &f, [=, &f](const QString& p) {
        const QJsonObject s = f.studio.get("file/sums", { { "path", p } });
        if (s.contains("error"))
            return;
        size->setText(s["size"].toString());
        crc->setText(s["crc"].toString());
        md5->setText(s["md5"].toString());
    });
}

// Choix de la destination, commun au fichier joint et au dossier joint (sans nom de fichier).
struct Place {
    QComboBox* to;
    QLineEdit *sub, *name;
    bool folder;
    void suggest(const QString& found) const
    {
        QLineEdit* e = folder && to->currentData().toInt() != Path ? sub : name;
        if (e->text().trimmed().isEmpty())
            e->setText(found);
    }
};

static Place destination(Form& f, const QJsonObject& more, bool folder)
{
    auto* rows = f.rows(f.group("Destination"));
    const auto all = [&](const char* key) {
        QStringList out;
        for (const QJsonValue v : more[key].toArray())
            out << v.toString();
        return out;
    };
    const int was = f.data["to"].toInt();
    const QString base = f.data["base"].toString();
    auto* to = f.combo("to",
        { { Patcher, T("Folder of the patcher") }, { Target, T("Next to a target") }, { Known, T("System folder") },
            { Variable, T("Folder of a variable ([Set Folder])") }, { Ask, T("Folder chosen by the user") }, { Path, T("Free path") } });
    const auto base_ = [&](int kind, const QStringList& items) {
        auto* c = f.suggested("base", items);
        c->setEditText(was == kind ? base : items.value(0));
        return c;
    };
    auto *targets = base_(Target, all("targets")), *variables = base_(Variable, all("variables"));
    targets->setObjectName("baseTarget");
    variables->setObjectName("baseVariable");
    auto* known = knownFolder(f, "known");
    auto *sub = new QLineEdit, *name = new QLineEdit;
    sub->setObjectName("sub");
    name->setObjectName("name");
    sub->setPlaceholderText(T("none"));
    auto* result = new QLabel;
    result->setWordWrap(true);
    result->setTextInteractionFlags(Qt::TextSelectableByMouse);

    // Hors du chemin libre, le sous-dossier et le nom ont chacun leur champ.
    const auto split = [=] {
        const QString s = name->text().replace('\\', '/');
        const qsizetype cut = folder ? s.size() : s.lastIndexOf('/');
        sub->setText(cut < 0 ? QString() : s.left(cut));
        name->setText(cut < 0 ? s : s.mid(cut + 1));
    };
    const auto path = [=] {
        if (to->currentData().toInt() == Path)
            return name->text().trimmed();
        QString s = sub->text().trimmed().replace('\\', '/');
        while (s.endsWith('/'))
            s.chop(1);
        return folder ? s : s.isEmpty() ? name->text().trimmed() : s + '/' + name->text().trimmed();
    };
    name->setText(f.data["path"].toString());
    if (was != Path)
        split();

    rows->addRow(T("Export to"), to);
    rows->addRow(T("Target"), targets);
    rows->addRow(T("Variable"), variables);
    rows->addRow(T("Folder"), known);
    rows->addRow(T("Subfolder"), sub);
    tip(rows, sub, T("created if needed:\n  plugins\n  data/lang/fr\n  ../mods"));
    rows->addRow(folder ? T("Path") : T("Filename"), name);
    tip(rows, name,
        folder ? "'mods'\n'%APPDATA%\\Game\\mods'\n'%rustine_last_path%/mods'"
               : "'myfile.exe'\n'%windir%\\system32\\myfile.exe'\n'subfolder/myfile.exe'\n'%rustine_last_path%/myfile.exe'");
    rows->addRow(T("Result"), result);

    const auto chosen = [=] {
        switch (to->currentData().toInt()) {
        case Target:
            return targets->currentText().trimmed();
        case Variable:
            return variables->currentText().trimmed();
        default:
            return QString();
        }
    };
    f.onSave([=](QJsonObject& o) {
        o["path"] = path();
        o["base"] = chosen();
    });
    const auto show = [=, &f] {
        const int t = to->currentData().toInt();
        rows->setRowVisible(targets, t == Target);
        rows->setRowVisible(variables, t == Variable);
        rows->setRowVisible(known, t == Known);
        rows->setRowVisible(sub, t != Path);
        rows->setRowVisible(name, !folder || t == Path);
        to->setToolTip(t == Ask ? T("asked once for all the attached files") : QString());
        if (t == Known) {
            const QJsonArray p = f.studio.fixed()["places"].toArray().at(known->currentIndex()).toArray();
            result->setText(
                QString("Windows: %1\\%2\nLinux: %3/%4").arg(p.at(0).toString(), path().replace('/', '\\'), p.at(1).toString(), path()));
        } else {
            const QJsonObject r = f.studio.get(
                "destination", { { "path", path() }, { "to", t }, { "base", chosen().remove('%') }, { "known", known->currentIndex() } });
            result->setText(r["text"].toString());
        }
    };
    QObject::connect(to, &QComboBox::currentIndexChanged, &f, [=, before = was]() mutable {
        const int now = to->currentData().toInt();
        // Le sous-dossier rejoint le chemin libre, et inversement.
        if (before != Path && now == Path) {
            const QString s = sub->text().trimmed();
            if (folder)
                name->setText(s);
            else if (!s.isEmpty())
                name->setText(s + '/' + name->text().trimmed());
            sub->clear();
        } else if (before == Path && now != Path) {
            split();
        }
        before = now;
        show();
    });
    for (auto* e : { sub, name })
        QObject::connect(e, &QLineEdit::textChanged, &f, show);
    for (auto* c : { targets, variables })
        QObject::connect(c, &QComboBox::editTextChanged, &f, show);
    QObject::connect(known, &QComboBox::currentIndexChanged, &f, show);
    show();
    return { to, sub, name, folder };
}

static QComboBox* ifExists(Form& f, bool folder)
{
    auto* c = f.combo("ifExists",
        numbered({ T("ask the user"), T("overwrite"), T("keep the existing file"), T("export under another name"),
            T("overwrite if different") }));
    const auto show = [=] {
        const int i = c->currentIndex();
        c->setToolTip(i == 0 && folder ? T("a single question for the whole folder")
                : i == 3               ? T("file (1).txt, file (2).txt...")
                                       : QString());
    };
    QObject::connect(c, &QComboBox::currentIndexChanged, &f, show);
    show();
    return c;
}

static void attachedFile(Form& f, const QJsonObject& more)
{
    const Place place = destination(f, more, false);
    auto* line = new QHBoxLayout;
    f.group("File")->addLayout(line);
    auto* size = new QLabel(T("%1 Byte").arg(f.data["bytes"].toInt()));
    const auto load = [=, &f](const QString& p) {
        QJsonObject r;
        if (p.isEmpty() || !f.studio.ask(&f, "draft/load", { { "path", p } }, r))
            return;
        size->setText(T("%1 Byte").arg(r["bytes"].toInt()));
        size->setToolTip(QDir::toNativeSeparators(p));
        place.suggest(r["name"].toString());
    };
    line->addWidget(f.button("&load", [=, &f] { load(ask::open(&f, f.studio, "files", T("Open"))); }));
    line->addWidget(f.button("&export file", [=, &f] {
        const QString p = ask::save(&f, f.studio, "files", T("Export"), QFileInfo(place.name->text()).fileName());
        QJsonObject r;
        if (!p.isEmpty())
            f.studio.ask(&f, "draft/export", { { "path", p } }, r);
    }));
    line->addWidget(size);
    line->addStretch();
    QObject::connect(new DropFilter(&f), &DropFilter::dropped, &f, [=](const QStringList& all) { load(all.first()); });

    auto* attributes = new QGridLayout;
    f.group("File Attributes")->addLayout(attributes);
    static const std::pair<const char*, const char*> kinds[] = { { "hidden", "hidden" }, { "readonly", "readonly" }, { "system", "system" },
        { "compressed", "compressed" }, { "archive", "archive" }, { "executable", "executable (Linux)" } };
    QList<QCheckBox*> boxes;
    const QJsonObject set = f.data["attributes"].toObject();
    for (int i = 0; i < 6; i++) {
        auto* c = new QCheckBox(T(kinds[i].second));
        c->setChecked(set[kinds[i].first].toBool());
        if (i != 1 && i != 5)
            c->setToolTip(T("Windows only"));
        attributes->addWidget(c, i / 3, i % 3);
        boxes << c;
    }
    f.onSave([=](QJsonObject& o) {
        QJsonObject a;
        for (int i = 0; i < 6; i++)
            a[kinds[i].first] = boxes[i]->isChecked();
        o["attributes"] = a;
    });

    auto* run = f.group("execute file - settings");
    auto* execute = f.check("execute", "execute file after export");
    run->addWidget(execute);
    auto* settings = new QWidget;
    run->addWidget(settings);
    auto* rows = new QFormLayout(settings);
    rows->setContentsMargins({ });
    auto* both = new QHBoxLayout;
    both->addWidget(f.check("wait", "wait for process", "...the patcher will continue patching\nafter the executed file terminates!"));
    both->addWidget(f.check("deleteAfter", "delete after execute"));
    both->addStretch();
    rows->addRow(both);
    auto* parameters = f.line("parameters");
    rows->addRow(T("commandline parameters"), parameters);
    tip(rows, parameters, T("...you can use the environment variable:\n%rustine_last_file% for last patched file"));
    settings->setEnabled(execute->isChecked());
    QObject::connect(execute, &QCheckBox::toggled, settings, &QWidget::setEnabled);

    auto* select = f.check("selectPath", "select exportpath", "...let the user of the patcher choose the exportpath");
    f.body->addWidget(select);
    auto* last = f.rows();
    auto* exists = ifExists(f, false);
    last->addRow(T("If the file exists"), exists);
    const auto follow = [=] {
        const bool free = place.to->currentData().toInt() == Path;
        select->setEnabled(free);
        exists->setEnabled(!(free && select->isChecked())); // le sélecteur demande déjà
    };
    QObject::connect(place.to, &QComboBox::currentIndexChanged, &f, follow);
    QObject::connect(select, &QCheckBox::toggled, &f, follow);
    follow();
}

static void attachedFolder(Form& f, const QJsonObject& more)
{
    const Place place = destination(f, more, true);
    auto* table = new QTableWidget(0, 3);
    table->setObjectName("files");
    table->setHorizontalHeaderLabels({ T("File"), T("Filesize"), T("executable (Linux)") });
    table->horizontalHeader()->setSectionResizeMode(0, QHeaderView::Stretch);
    table->verticalHeader()->hide();
    table->setSelectionBehavior(QAbstractItemView::SelectRows);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setMinimumHeight(200);
    auto* count = new QLabel;
    const auto show = [=](const QJsonObject& m) {
        const QJsonArray files = m["files"].toArray(), empty = m["emptyFolders"].toArray();
        table->setRowCount(int(files.size() + empty.size()));
        double bytes = 0;
        for (int r = 0; r < files.size(); r++) {
            const QJsonObject o = files[r].toObject();
            bytes += o["size"].toDouble();
            table->setItem(r, 0, new QTableWidgetItem(o["path"].toString()));
            table->setItem(r, 1, new QTableWidgetItem(QString::number(o["size"].toDouble(), 'f', 0)));
            table->setItem(r, 2, new QTableWidgetItem(o["executable"].toBool() ? T("yes") : QString()));
        }
        for (int r = 0; r < empty.size(); r++) {
            table->setItem(int(files.size()) + r, 0, new QTableWidgetItem(empty[r].toString() + '/'));
            table->setItem(int(files.size()) + r, 1, new QTableWidgetItem(T("empty folder")));
            table->setItem(int(files.size()) + r, 2, new QTableWidgetItem);
        }
        table->clearSelection();
        count->setText(T("%1 files, %2 bytes").arg(files.size()).arg(bytes, 0, 'f', 0));
    };
    const auto load = [=, &f](const QString& dir) {
        if (dir.isEmpty())
            return;
        const int mb = f.studio.get("folder/size", { { "path", dir } })["mb"].toInt();
        if (mb > 200 && !ask::yes(&f, T("This folder contains %1 MB. Every patch will be that big. Continue?").arg(mb)))
            return;
        QJsonObject r;
        if (!f.studio.ask(&f, "draft/folder", { { "path", dir } }, r))
            return;
        show(r["module"].toObject());
        place.suggest(r["name"].toString());
    };
    auto* line = new QHBoxLayout;
    f.body->addLayout(line);
    line->addWidget(f.button("&load a folder", [=, &f] { load(ask::folder(&f, f.studio, "folders", T("Folder to attach"))); }));
    line->addWidget(f.button("&Remove", [=, &f] {
        QJsonArray rows;
        for (const auto& i : table->selectionModel()->selectedRows())
            rows << i.row();
        show(f.studio.get("draft/folder/remove", { { "rows", rows } })["module"].toObject());
    }));
    line->addWidget(count);
    line->addStretch();
    f.body->addWidget(table, 1);
    f.rows()->addRow(T("If a file exists"), ifExists(f, true));
    QObject::connect(new DropFilter(&f), &DropFilter::dropped, &f, [=](const QStringList& all) {
        for (const QString& p : all)
            if (QFileInfo(p).isDir())
                return load(p);
    });
    show(f.data);
}

static void deleteFile(Form& f)
{
    f.rows()->addRow(T("File"), target(f));
    f.body->addWidget(note("The file is kept as *.bak and Restore puts it back."));
}

static void moveFile(Form& f)
{
    auto* rows = f.rows();
    rows->addRow(T("File"), target(f, "source"));
    auto* to = f.line("destination");
    rows->addRow(T("Move to"), to);
    tip(rows, to, T("new name, or a folder:\n  old/program.exe\n  %rustine_last_path%/old/"));
    f.body->addWidget(f.check("overwrite", "overwrite existing file"));
}

static void fileTime(Form& f)
{
    f.radio("write", { { false, T("read the dates of this file") }, { true, T("write the dates read before to this file") } }, f.body);
    auto* rows = f.rows();
    rows->addRow(T("File"), target(f));
    auto* name = f.line("variable");
    rows->addRow(T("Stored as"), name);
    tip(rows, name, T("any name: it links the module that reads the dates to the one that writes them"));
    auto* dates = f.group("Dates");
    dates->addWidget(f.check("created", "creation (Windows only)"));
    dates->addWidget(f.check("accessed", "last access"));
    dates->addWidget(f.check("modified", "last change"));
    auto* write = f.findChild<QRadioButton*>("write1");
    dates->parentWidget()->setEnabled(write->isChecked());
    QObject::connect(write, &QRadioButton::toggled, dates->parentWidget(), &QWidget::setEnabled);
}

static void findNextFile(Form& f)
{
    auto* rows = f.rows();
    auto *folder = f.line("folder", T("folder of the patcher")), *name = f.line("name");
    rows->addRow(T("Folder"), folder);
    rows->addRow(T("Filename"), name);
    tip(rows, folder, "%rustine_last_path%\n%windir%\\system32\nsubfolder");
    tip(rows, name, "*.exe\nlib?.so*");
    rows->addRow(f.check("subfolders", "search in subfolders"));
    rows->addRow(T("Variable"), f.line("variable"));
    f.body->addWidget(note(
        "Each time this module runs, the variable receives the next file. It fails when there are no more files. To patch them all:\n1. [Find Next File]\n2. [Event] if it fails: go to the end\n3. a patch whose target is %found_file%\n4. [Event] any result: go to 1"));
}

static void logMessage(Form& f)
{
    f.body->addWidget(f.area("text", 10), 1);
    f.body->addWidget(f.check("resolveEnv", "resolve environment variables"));
}

static void event(Form& f, const QJsonObject& more)
{
    f.rows()->addRow(T("if last module"), f.combo("when", numbered({ T("fails"), T("succeeds"), T("any result") })));
    f.radio("stop", { { true, T("stop patching") }, { false, T("go to") } }, f.body);
    auto* to = new QComboBox;
    to->setObjectName("to");
    guardWheel(to);
    to->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
    for (const QJsonValue p : more["places"].toArray())
        to->addItem(p["name"].toString(), p["at"].toInt());
    to->setCurrentIndex(to->findData(more["to"].toInt()));
    f.body->addWidget(to);
    auto* go = f.findChild<QRadioButton*>("stop1");
    to->setEnabled(go->isChecked());
    QObject::connect(go, &QRadioButton::toggled, to, &QWidget::setEnabled);
}

static void windowsCheck(Form& f)
{
    Choices versions;
    for (const QJsonValue v : f.studio.fixed()["versions"].toArray())
        versions << qMakePair(v.toArray().at(1), v.toArray().at(0).toString());
    auto* rows = f.rows();
    rows->addRow(T("Version"), f.combo("build", versions));
    rows->addRow("", f.combo("match", numbered({ T("exactly"), T("this version or newer"), T("this version or older") })));
    rows->addRow(T("Edition"), f.combo("edition", numbered({ T("any"), "Desktop", "Server" })));
    rows->addRow(T("Processor"), f.combo("arch", numbered({ T("any"), "x64", "ARM64" })));
    f.body->addWidget(note("Always fails on Linux: with an [Event], a script can tell the two systems apart."));
}

// ---------------------------------------------------------------- chercher et remplacer

static bool snrEntry(Form& parent, QJsonObject& e)
{
    Form f(parent.studio, &parent, T("Edit Search and Replace Pattern"), e, 780);
    f.group("Search Pattern")->addWidget(f.pattern("search"));
    f.group("Replace Pattern")->addWidget(f.pattern("replace"));
    auto* both = new QHBoxLayout;
    f.body->addLayout(both);
    auto *left = new QVBoxLayout, *right = new QVBoxLayout;
    both->addLayout(left, 1);
    both->addLayout(right, 1);
    f.group("Comment", left)->addWidget(f.area("comment", 4));
    auto* which = f.group("Occurrence", right);
    auto* all = new QCheckBox(T("Patch All"));
    all->setObjectName("all");
    all->setToolTip(T("check this if you want to patch all matches of a pattern"));
    all->setChecked(e["match"].toInt() == 0);
    which->addWidget(all);
    which->addWidget(new QLabel(T("or...")));
    auto* nth = f.spin("match", 1, 1000000, T(". match only"));
    nth->setPrefix("# ");
    nth->setDisabled(all->isChecked());
    QObject::connect(all, &QCheckBox::toggled, nth, &QWidget::setDisabled);
    which->addWidget(nth);
    which->addStretch();
    f.onSave([=](QJsonObject& o) {
        if (all->isChecked())
            o["match"] = 0;
    });
    return editEntry(f, "searchReplace", e);
}

static const char* const USED = "when a file is used by the system\nthe patcher will try to patch it anyway...";
static const char* const CHECKSUM
    = "Fixes the CheckSum in IMAGE_OPTIONAL_HEADER after patching.\nNeeded for drivers and for DLLs loaded at boot time.";
static void fileOptions(Form& f, QVBoxLayout* in)
{
    in->addWidget(f.check("tryUsed", "Try patching &used file", USED));
    in->addWidget(f.check("keepTime", "Keep original file time"));
    in->addWidget(f.check("fixChecksum", "Fix PE CheckSum", CHECKSUM));
}

static void searchReplace(Form& f)
{
    auto* file = target(f);
    f.group("Target File")->addWidget(file);
    const auto text = [](const QJsonObject& e, int c) {
        if (c == 2)
            return e["match"].toInt() ? QString::number(e["match"].toInt()) : T("All");
        return e[c == 0 ? "search" : c == 1 ? "replace" : "comment"].toString();
    };
    auto* all = list(f, { { "match", 1 } }, { T("Search Pattern"), T("Replace Pattern"), "#", T("Comment") }, text,
        [&f](QJsonObject& e) { return snrEntry(f, e); });
    auto* line = new QHBoxLayout;
    f.body->addLayout(line);
    line->addWidget(f.button("compare files", [=, &f] {
        QJsonObject r;
        if (!tools::comparePatterns(&f, f.studio, r))
            return;
        all->append(r["entries"].toArray());
        if (file->text().isEmpty())
            file->edit->setText(r["name"].toString());
    }));
    line->addWidget(f.button("check &occurrence", [=, &f] {
        const QString p = all->current() < 0 ? QString() : all->rows()[all->current()]["search"].toString();
        tools::occurrences(&f, f.studio, p, file->last);
    }));
    line->addWidget(f.button("String2&Hex", [&f] { tools::textToHex(&f, f.studio); }));
    line->addStretch();
    f.body->addWidget(all, 1);
    fileOptions(f, f.body);
}

// ---------------------------------------------------------------- loader

static bool loaderEntry(Form& parent, QJsonObject& e)
{
    Form f(parent.studio, &parent, T("Memory Patch"), e, 640);
    auto* rows = f.rows();
    auto* library = f.line("library", T("the program itself"));
    rows->addRow(T("Library"), library);
    tip(rows, library, T("Name of a library loaded by the program: engine.dll, libgame.so*"));
    f.radio("useAddress", { { false, T("search the bytes") }, { true, T("at the address (RVA)") } }, f.body);
    auto* at = f.findChild<QRadioButton*>("useAddress1");
    auto* below = f.rows();
    auto* address = f.hex("address", true);
    below->addRow(T("Address"), address);
    auto *search = f.pattern("search"), *replace = f.pattern("replace");
    below->addRow(T("Search Pattern"), search);
    tip(below, search,
        T("With an address: the bytes expected there. Leave blank to skip the check,\nbut not for a packed program: it would be patched before it is unpacked."));
    below->addRow(T("Replace Pattern"), replace);
    auto* nth = f.spin("match", 0, 1000000);
    nth->setSpecialValueText(T("All"));
    below->addRow(T("Occurrence"), nth);
    const auto follow = [=] {
        address->setEnabled(at->isChecked());
        nth->setDisabled(at->isChecked());
    };
    QObject::connect(at, &QRadioButton::toggled, &f, follow);
    follow();
    QJsonObject kept;
    f.accepting = [&] {
        if (at->isChecked() && address->text().trimmed().isEmpty()) {
            ask::alert(&f, T(FILL_ALL));
            return false;
        }
        return f.studio.ask(&f, "entry/check", { { "kind", "loader" }, { "entry", f.value() } }, kept);
    };
    if (!f.exec())
        return false;
    e = kept;
    return true;
}

static void loader(Form& f)
{
    auto* rows = f.rows();
    rows->addRow(T("Program"), target(f));
    rows->addRow(T("commandline parameters"), f.line("parameters"));
    auto* wait = new QWidget;
    auto* line = new QHBoxLayout(wait);
    line->setContentsMargins({ });
    line->addWidget(f.spin("timeout", 0, 3600, " s"));
    line->addWidget(f.check("wait", "wait for the end of the program"));
    line->addStretch();
    rows->addRow(T("search for at most"), wait);
    tip(rows, wait,
        T("A packed program first unpacks itself, and some libraries are loaded late:\nthe bytes are searched until this time has passed."));
    const auto text = [](const QJsonObject& e, int c) {
        const bool at = e["useAddress"].toBool();
        switch (c) {
        case 0:
            return e["library"].toString();
        case 1:
            return at ? QString("%1").arg(e["address"].toString().toULongLong(nullptr, 16), 8, 16, QChar('0')).toUpper() : QString();
        case 2:
            return e["search"].toString();
        case 3:
            return e["replace"].toString();
        default:
            return at ? QString() : e["match"].toInt() ? QString::number(e["match"].toInt()) : T("All");
        }
    };
    auto* all = list(f, { }, { T("Library"), T("Address"), T("Search Pattern"), T("Replace Pattern"), T("Occurrence") }, text,
        [&f](QJsonObject& e) { return loaderEntry(f, e); });
    f.body->addWidget(all, 1);
    f.body->addWidget(note(
        "The program is started, then changed in memory: its file stays untouched. For a loader without a window, see the options under the patcher window."));
    f.body->addWidget(f.button("compare files",
                          [=, &f] {
                              QJsonObject r;
                              if (tools::compareLoader(&f, f.studio, r))
                                  all->append(r["entries"].toArray());
                          }),
        0, Qt::AlignLeft);
}

// ---------------------------------------------------------------- choisir un dossier

static bool folderEntry(Form& parent, QJsonObject& e)
{
    Form f(parent.studio, &parent, T("Folder to Try"), e, 520, "&OK");
    auto* rows = f.rows();
    auto* from = f.combo("from", numbered({ T("Path"), T("System folder"), T("Registry value") }));
    rows->addRow(T("Search in"), from);
    auto *path = f.line("path"), *value = f.line("value");
    auto* known = knownFolder(f, "known");
    auto* reg64 = bits64(f);
    rows->addRow(T("Path"), path);
    rows->addRow(T("Folder"), known);
    rows->addRow(T("Value"), value);
    rows->addRow(reg64);
    rows->addRow(T("Subfolder"), f.line("subfolder", T("none")));
    const auto follow = [=] {
        const int k = from->currentIndex();
        rows->setRowVisible(path, k != 1);
        rows->setRowVisible(known, k == 1);
        rows->setRowVisible(value, k == 2);
        rows->setRowVisible(reg64, k == 2);
        path->setPlaceholderText(k == 2 ? "HKEY_LOCAL_MACHINE\\SOFTWARE\\Game" : "");
        path->setToolTip(k == 2 ? T("registry key; the value may contain a folder, or a file of this folder")
                                : T("a folder, or a file whose folder is taken:\n  C:\\Games\\Game\n  ~/.local/share/game\n  game.exe"));
    };
    QObject::connect(from, &QComboBox::currentIndexChanged, &f, follow);
    follow();
    return editEntry(f, "setFolder", e);
}

static void setFolder(Form& f)
{
    auto* rows = f.rows();
    auto *variable = f.line("variable"), *contains = f.line("contains", T("no check"));
    rows->addRow(T("Variable"), variable);
    rows->addRow(T("Must contain"), contains);
    tip(rows, variable, T("the other modules then use it in their paths: %folder%/data/file.txt"));
    tip(rows, contains, T("a file or a folder found in the right folder:\n  game.exe\n  bin/game"));
    const auto text = [known = names(f.studio.fixed()["folders"])](const QJsonObject& e, int c) {
        const int from = e["from"].toInt();
        if (c == 0)
            return from == 0 ? T("Path") : from == 1 ? T("System folder") : T("Registry value");
        if (c == 2)
            return e["subfolder"].toString();
        return from == 1 ? known.value(e["known"].toInt())
            : from == 2  ? e["path"].toString() + " : " + e["value"].toString()
                         : e["path"].toString();
    };
    f.body->addWidget(list(f, { { "known", 7 } }, { T("Search in"), T("Path"), T("Subfolder") }, text,
                          [&f](QJsonObject& e) { return folderEntry(f, e); }),
        1);
    f.body->addWidget(f.check("ask", "not found: ask the user to select the folder"));
    f.body->addWidget(note(
        "The folders are tried in order and the first one that exists is kept. The module fails if none is right: an [Event] can handle it. Restore searches for the folder again, and may ask the question again."));
}

// ---------------------------------------------------------------- patch par offset

// Les lignes restent en Rust : il peut y en avoir des millions.
class OffsetModel : public QAbstractTableModel {
public:
    explicit OffsetModel(Studio& s, QObject* parent)
        : QAbstractTableModel(parent)
        , studio(s)
    {
    }
    int rowCount(const QModelIndex& p = { }) const override { return p.isValid() ? 0 : rq_offset_count(studio.raw()); }
    int columnCount(const QModelIndex& = { }) const override { return 3; }
    QVariant data(const QModelIndex& i, int role) const override
    {
        uint64_t offset;
        uint8_t bytes[2];
        if (role != Qt::DisplayRole || !rq_offset(studio.raw(), i.row(), &offset, &bytes[0], &bytes[1]))
            return { };
        const int c = i.column();
        return QString("%1").arg(c ? quint64(bytes[c - 1]) : quint64(offset), c ? 2 : 8, 16, QChar('0')).toUpper();
    }
    QVariant headerData(int c, Qt::Orientation o, int role) const override
    {
        if (role != Qt::DisplayRole || o != Qt::Horizontal)
            return { };
        return c == 1 ? T("Old Byte") : c == 2 ? T("New Byte") : mode == 0 ? T("RAW Offset") : QString(mode == 1 ? "VA" : "RVA");
    }
    void reload()
    {
        beginResetModel();
        endResetModel();
    }
    int mode = 0;

private:
    Studio& studio;
};

static void offsetPatch(Form& f)
{
    auto* box = f.group("Target File");
    auto* file = target(f);
    f.rows(box)->addRow(T("File:"), file);
    auto* both = new QHBoxLayout;
    box->addLayout(both);
    auto *left = new QVBoxLayout, *right = new QVBoxLayout;
    both->addLayout(left, 1);
    both->addLayout(right, 1);
    auto* sizes = f.rows(left);
    auto *oldSize = f.hex("oldSize", false), *newSize = f.hex("newSize", false), *crc = f.hex("crc", f.data["checkCrc"].toBool(), true);
    sizes->addRow(T("Old Filesize"), oldSize);
    sizes->addRow(T("New Filesize"), newSize);
    sizes->addRow("CRC32:", crc);
    tip(sizes, oldSize, T("size of the original file (hexadecimal)\nleave blank to skip the filesize check"));
    tip(sizes, newSize, T("leave blank to keep the original filesize"));
    auto* checkCrc = f.check("checkCrc", "Enable CRC32 check");
    left->addWidget(checkCrc);
    right->addWidget(f.check("skipOldBytes", "Don't check original (old) bytes"));
    fileOptions(f, right);
    right->addStretch();
    auto* modes = f.combo("mode", numbered({ T("File Offset"), T("Virtual Address (VA)"), T("Relative Virtual Address (RVA)") }));
    auto* modeRow = f.rows(box);
    modeRow->addRow(T("Patchmode"), modes);
    tip(modeRow, modes, T("Addresses of a PE or ELF file, converted to file offsets by the patcher."));

    auto* model = new OffsetModel(f.studio, &f);
    auto* table = new QTableView;
    table->setObjectName("offsets");
    table->setModel(model);
    table->setSelectionBehavior(QAbstractItemView::SelectRows);
    table->verticalHeader()->hide();
    table->verticalHeader()->setDefaultSectionSize(table->fontMetrics().height() + 6);
    table->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
    table->setMinimumHeight(230);
    auto* items = new QLabel;
    const auto show = [=](int row) {
        model->mode = modes->currentIndex();
        model->reload();
        items->setText(T("Items") + "  <b>" + QString::number(model->rowCount()) + "</b>");
        if (row >= 0 && row < model->rowCount())
            table->selectRow(row);
    };
    QObject::connect(modes, &QComboBox::currentIndexChanged, &f, [=] { show(table->currentIndex().row()); });

    auto* compare = f.group("Compare Files");
    auto* files = f.rows(compare);
    auto *original = new FileField(f.studio, false), *patched = new FileField(f.studio, false);
    original->edit->setObjectName("original");
    patched->edit->setObjectName("patched");
    files->addRow(T("Original File:"), original);
    files->addRow(T("Patched File:"), patched);
    compare->addWidget(
        f.button("Co&mpare",
            [=, &f] {
                QJsonObject r;
                if (!f.studio.ask(&f, "offsets/compare",
                        { { "original", original->text() }, { "patched", patched->text() }, { "mode", modes->currentIndex() } }, r))
                    return;
                oldSize->setText(r["oldSize"].toString());
                newSize->setText(r["newSize"].toString());
                crc->setText(r["crc"].toString());
                if (file->text().isEmpty())
                    file->edit->setText(r["name"].toString());
                show(-1);
                if (!r["note"].toString().isEmpty())
                    ask::alert(&f, r["note"].toString());
            }),
        0, Qt::AlignLeft);

    auto* below = new QHBoxLayout;
    f.body->addLayout(below, 1);
    below->addWidget(table, 1);
    auto* side = new QVBoxLayout;
    below->addLayout(side);
    auto* edit = f.group("Add and Edit", side);
    // Ces champs ne vont pas dans le module.
    const auto field = [&](const char* name, const char* id) {
        auto* e = new QLineEdit;
        e->setObjectName(id);
        edit->addWidget(new QLabel(T(name)));
        edit->addWidget(e);
        return e;
    };
    auto *offset = field("Offset", "offset"), *before = field("Original Byte", "oldByte"), *after = field("Patched Byte", "newByte");
    QObject::connect(table->selectionModel(), &QItemSelectionModel::currentRowChanged, &f, [=](const QModelIndex& i) {
        if (!i.isValid())
            return;
        offset->setText(i.siblingAtColumn(0).data().toString());
        before->setText(i.siblingAtColumn(1).data().toString());
        after->setText(i.siblingAtColumn(2).data().toString());
    });
    const auto put = [=, &f](bool add) {
        for (auto* e : { offset, before, after }) {
            bool ok = false;
            e->text().trimmed().toULongLong(&ok, 16);
            if (!ok)
                return ask::alert(&f, T(FILL_ALL));
        }
        const int row = table->selectionModel()->hasSelection() ? table->currentIndex().row() : -1;
        if (!add && row < 0)
            return ask::alert(&f, T("Select an item from table!"));
        QJsonObject e { { "offset", offset->text().trimmed() }, { "old", before->text().trimmed() }, { "new", after->text().trimmed() } };
        if (!add)
            e["row"] = row;
        QJsonObject r;
        if (f.studio.ask(&f, "offsets/put", e, r))
            show(add ? model->rowCount() : row);
        if (add && !r.contains("error"))
            table->selectRow(model->rowCount() - 1);
    };
    auto* line = new QHBoxLayout;
    edit->addLayout(line);
    line->addWidget(f.button("&Edit", [=] { put(false); }));
    line->addWidget(f.button("&Add", [=] { put(true); }));
    line->addWidget(f.button("&Remove", [=, &f] {
        QJsonArray rows;
        int first = -1;
        for (const auto& i : table->selectionModel()->selectedRows()) {
            rows << i.row();
            first = first < 0 ? i.row() : std::min(first, i.row());
        }
        f.studio.call("offsets/remove", { { "rows", rows } });
        show(std::min(first, model->rowCount() - 1));
    }));
    edit->addWidget(f.button("Clear &List", [=, &f] {
        f.studio.call("offsets/clear");
        show(-1);
    }));
    edit->addWidget(f.button("Import Hexpattern", [=, &f] {
        if (tools::importHex(&f, f.studio))
            show(model->rowCount() - 1);
    }));
    auto* order = new QHBoxLayout;
    side->addLayout(order);
    order->addWidget(items);
    order->addStretch();
    for (const int by : { -1, 1 })
        order->addWidget(f.button(by < 0 ? "&Up" : "&Down", [=, &f] {
            const int row = table->selectionModel()->hasSelection() ? table->currentIndex().row() : -1, to = row + by;
            if (row < 0 || to < 0 || to >= model->rowCount())
                return;
            f.studio.call("offsets/swap", { { "a", row }, { "b", to } });
            show(to);
        }));
    side->addStretch();
    f.accepting = [=, &f] {
        if (!checkCrc->isChecked() || !crc->text().trimmed().isEmpty())
            return true;
        ask::alert(&f, T("Enter the CRC32 of the original file, or disable the check."));
        return false;
    };
    show(-1);
}

// ----------------------------------------------------------------

bool editModule(QWidget* window, Studio& s, int row)
{
    s.commit();
    const QJsonObject open = s.get("draft/open", { { "row", row } });
    const QJsonObject module = open["module"].toObject();
    const QString kind = module["module"].toString();
    struct Kind {
        const char *key, *title, *save;
        int width;
        std::function<void(Form&)> fill;
    };
    const auto with = [&](void (*fill)(Form&, const QJsonObject&)) { return [&open, fill](Form& f) { fill(f, open); }; };
    const Kind kinds[] = {
        { "registryPaths", "Get Registry Value", "Save", 800, registryPaths },
        { "registryCheck", "Registry Check", "&OK", 520, registryCheck },
        { "registryPatch", "Registry Patch", "Save", 800, registryPatch },
        { "offsetPatch", "Offset Patchdata", "Save", 860, offsetPatch },
        { "searchReplace", "Search and Replace Patch", "Save", 820, searchReplace },
        { "textPatch", "Text Patch", "Save", 800, textPatch },
        { "fileCheck", "File Check", "&OK", 560, fileCheck },
        { "attachedFile", "Attached File", "&OK", 620, with(attachedFile) },
        { "event", "Event", "Save", 440, with(event) },
        { "deleteFile", "Delete File", "Save", 520, deleteFile },
        { "moveFile", "Move File", "Save", 520, moveFile },
        { "fileTime", "File Time", "Save", 520, fileTime },
        { "findNextFile", "Find Next File", "Save", 520, findNextFile },
        { "logMessage", "Log Message", "Save", 520, logMessage },
        { "windowsCheck", "Check Windows Version", "Save", 520, windowsCheck },
        { "loader", "Loader", "Save", 800, loader },
        { "setFolder", "Set Folder", "Save", 800, setFolder },
        { "attachedFolder", "Attached Folder", "&OK", 800, with(attachedFolder) },
    };
    const auto* k = std::find_if(std::begin(kinds), std::end(kinds), [&](const Kind& k) { return kind == k.key; });
    if (k == std::end(kinds))
        return false;
    Form f(s, window, T(k->title), module, k->width, k->save);
    k->fill(f);
    const auto first = std::exchange(f.accepting, nullptr);
    f.accepting = [&] {
        if (!first())
            return false;
        QJsonObject arguments { { "module", f.value() } }, reply;
        if (auto* to = f.findChild<QComboBox*>("to"); to && kind == "event")
            arguments["to"] = to->currentData().toInt();
        if (!s.ask(&f, "draft/check", arguments, reply))
            return false;
        if (!reply.contains("ask"))
            return true;
        if (!ask::yes(&f, reply["ask"].toString()))
            return false;
        arguments["sure"] = true;
        return s.ask(&f, "draft/check", arguments, reply);
    };
    const bool saved = f.exec();
    s.call("draft/close");
    if (saved)
        emit s.changed();
    return saved;
}
