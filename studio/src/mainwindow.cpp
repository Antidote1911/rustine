#include "mainwindow.h"
#include "ask.h"
#include "dialogs.h"
#include "look.h"
#include "lookdialogs.h"
#include "output.h"
#include "preview.h"
#include "script.h"
#include "studio.h"
#include "theme.h"
#include <QApplication>
#include <QCheckBox>
#include <QClipboard>
#include <QCloseEvent>
#include <QDesktopServices>
#include <QDir>
#include <QDockWidget>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QLabel>
#include <QMenu>
#include <QMenuBar>
#include <QPushButton>
#include <QRegularExpression>
#include <QScrollArea>
#include <QSettings>
#include <QSpinBox>
#include <QToolBar>
#include <QToolButton>
#include <QUrl>

static const char* const projects = "Rustine projects (*.rustine *.nopi);;All files (*)";
enum Role { Module = Qt::UserRole, Path, Sum };

static void openOutside(const QString& p) { QDesktopServices::openUrl(QUrl::fromLocalFile(p)); }

MainWindow::MainWindow(Studio& s)
    : studio(s)
{
    setWindowIcon(QIcon(":/icon.png"));
    setDockOptions(AnimatedDocks | AllowNestedDocks | AllowTabbedDocks);
    setCorner(Qt::BottomLeftCorner, Qt::LeftDockWidgetArea);
    setCorner(Qt::BottomRightCorner, Qt::RightDockWidgetArea);
    setCentralWidget(center());
    makeActions();
    auto* left = dock("Patch Script", "scriptDock", scriptPanel(), Qt::LeftDockWidgetArea);
    output = new OutputPanel(studio);
    dock("Output", "outputDock", output, Qt::LeftDockWidgetArea);
    look = new LookPanel(studio);
    auto* right = dock("Look", "lookDock", look, Qt::RightDockWidgetArea);
    checks = new QListWidget;
    checks->setObjectName("checks");
    checks->setWordWrap(true);
    checks->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    checks->setContextMenuPolicy(Qt::CustomContextMenu);
    checks->setMinimumHeight(60);
    auto* below = dock("Checks", "checksDock", checks, Qt::BottomDockWidgetArea);
    menus();

    connect(checks, &QListWidget::itemDoubleClicked, this, [this](QListWidgetItem* i) {
        if (i->data(Module).isValid())
            script->editAt(i->data(Module).toInt());
        else if (i->data(Path).isValid())
            openOutside(QFileInfo(i->data(Path).toString()).path());
    });
    connect(checks, &QListWidget::customContextMenuRequested, this, [this](QPoint at) {
        auto* i = checks->itemAt(at);
        const QString sum = i ? i->data(Sum).toString() : QString();
        if (sum.isEmpty())
            return;
        QMenu m;
        m.addAction(T("Copy SHA-256"), this, [sum] { QGuiApplication::clipboard()->setText(sum); });
        m.exec(checks->viewport()->mapToGlobal(at));
    });
    connect(script, &Script::menuAsked, this, [this](QPoint at) {
        QMenu m;
        moduleMenu(&m);
        for (QAction* a : m.actions())
            a->setShortcutVisibleInContextMenu(true);
        m.exec(at);
    });
    connect(preview, &Preview::selectionChanged, look, &LookPanel::refresh);
    connect(&studio, &Studio::changed, this, &MainWindow::refresh);
    connect(new DropFilter(this), &DropFilter::dropped, this, [this](const QStringList& all) { open(all.first()); });
    recovery.setSingleShot(true);
    recovery.setInterval(700);
    connect(&recovery, &QTimer::timeout, this, [this] { studio.call("recovery/update"); });
    qApp->installEventFilter(this);

    refresh();
    recovery.stop(); // rien n'a encore changé
    resize(1500, 920);
    resizeDocks({ left, right }, { 330, 370 }, Qt::Horizontal);
    resizeDocks({ below }, { 120 }, Qt::Vertical);
    layout = saveState();
    const QSettings kept(studio.fixed()["layout"].toString(), QSettings::IniFormat);
    restoreGeometry(kept.value("geometry").toByteArray());
    restoreState(kept.value("state").toByteArray());
}

MainWindow::~MainWindow() { disconnect(&studio, nullptr, this, nullptr); }

void MainWindow::keepLayout()
{
    QSettings kept(studio.fixed()["layout"].toString(), QSettings::IniFormat);
    kept.setValue("geometry", saveGeometry());
    kept.setValue("state", saveState());
}

QDockWidget* MainWindow::dock(const char* title, const char* name, QWidget* w, Qt::DockWidgetArea area)
{
    auto* d = new QDockWidget(T(title));
    d->setObjectName(name);
    d->setWidget(w);
    addDockWidget(area, d);
    return d;
}

// Chaque clic commence un nouveau geste, donc une nouvelle étape d'historique.
bool MainWindow::eventFilter(QObject* o, QEvent* e)
{
    if (e->type() == QEvent::MouseButtonPress && !QApplication::activeModalWidget())
        studio.call("gesture");
    return QMainWindow::eventFilter(o, e);
}

// ---------------------------------------------------------------- panneaux

QWidget* MainWindow::center()
{
    auto* page = new QWidget;
    auto* all = new QVBoxLayout(page);
    auto* hint = new QLabel(T("Click a text to change it. Drag a block to move it, its edges to resize it."));
    hint->setToolTip(T("Arrows: move   Del: hide   Alt: no snapping"));
    hint->setWordWrap(true);
    all->addWidget(hint);
    preview = new Preview(studio);
    auto* area = new QScrollArea;
    area->setWidget(preview);
    area->setAlignment(Qt::AlignCenter);
    area->setMinimumSize(320, 200);
    all->addWidget(area, 1);

    auto* row = new QHBoxLayout;
    all->addLayout(row);
    auto* grid = new QCheckBox(T("Grid (8 px)"));
    grid->setToolTip(T("Hold Alt to disable snapping."));
    grid->setChecked(studio.setting("grid").toBool());
    connect(grid, &QCheckBox::toggled, this, [this](bool on) {
        studio.set("grid", on);
        preview->update();
    });
    row->addWidget(grid);
    auto* zoom = new QSpinBox;
    zoom->setObjectName("zoom");
    zoom->setRange(50, 200);
    zoom->setSingleStep(10);
    zoom->setValue(100);
    zoom->setSuffix(" %");
    zoom->setToolTip("Zoom");
    connect(zoom, &QSpinBox::valueChanged, this, [this](int z) { preview->setZoom(z / 100.0); });
    row->addWidget(zoom);
    row->addStretch();
    auto* test = new QPushButton(T("Try preview"));
    connect(test, &QPushButton::clicked, this, [this] { looks::demo(this, studio); });
    row->addWidget(test);
    auto* png = new QPushButton(T("Export PNG..."));
    connect(png, &QPushButton::clicked, this, [this] {
        studio.commit();
        const QString p = ask::save(this, studio, "images", T("Export PNG..."), "preview.png", ".png", "PNG (*.png)");
        if (!p.isEmpty())
            studio.act("png", { { "path", p } }, this);
    });
    row->addWidget(png);
    for (const bool admin : { true, false }) {
        const char* key = admin ? "admin" : "loader";
        auto* c = new QCheckBox(admin ? T("Run patch with administrator rights") : T("No window: run the script at once (loader)"));
        c->setObjectName(key);
        c->setToolTip(admin
                ? T("UAC on Windows, pkexec on Linux.")
                : T("For a [Loader] module. The arguments of the patcher go to the program,\nand a message only appears if something fails."));
        connect(c, &QCheckBox::clicked, this, [this, key](bool on) { studio.act("info/set", { { key, on } }); });
        all->addWidget(c);
    }
    return page;
}

QWidget* MainWindow::scriptPanel()
{
    auto* page = new QWidget;
    auto* all = new QVBoxLayout(page);
    auto* row = new QHBoxLayout;
    all->addLayout(row);
    auto* add = new QPushButton(T("Add"));
    add->setObjectName("add");
    auto* kinds = new QMenu(add);
    script->fillAddMenu(kinds);
    add->setMenu(kinds);
    row->addWidget(add);
    for (const char* id : { "up", "down" }) {
        auto* b = new QToolButton;
        b->setArrowType(*id == 'u' ? Qt::UpArrow : Qt::DownArrow);
        b->setToolTip(actions[id]->text());
        connect(b, &QToolButton::clicked, actions[id], &QAction::trigger);
        row->addWidget(b);
    }
    row->addStretch();
    all->addWidget(script);
    return page;
}

// ---------------------------------------------------------------- actions et menus

void MainWindow::makeActions()
{
    script = new Script(studio);
    for (const Command& c : commands) {
        auto* a = new QAction(T(c.name), this);
        const QString id = c.id;
        connect(a, &QAction::triggered, this, [this, id] { run(id); });
        if (c.list) {
            a->setShortcutContext(Qt::WidgetShortcut);
            script->addAction(a);
        }
        actions[id] = a;
    }
    actions["new"]->setIcon(QIcon(":/studio-new.svg"));
    actions["open"]->setIcon(QIcon(":/studio-open.svg"));
    actions["save"]->setIcon(QIcon(":/studio-save.svg"));
    actions["simulate"]->setToolTip(T("shows what the Linux patch would do, without writing anything"));
    applyKeys();
}

void MainWindow::applyKeys()
{
    for (const Command& c : commands)
        actions[c.id]->setShortcut(shortcut(studio, c));
}

void MainWindow::moduleMenu(QMenu* m)
{
    m->addAction(actions["edit"]);
    script->fillAddMenu(m->addMenu(T("Add")));
    for (const char* id : { "remove", "copy", "paste", "up", "down" })
        m->addAction(actions[id]);
    m->addSeparator();
    m->addAction(T("Clear List"), this, [this] {
         if (ask::yes(this, T("Remove all modules?")))
             studio.act("module/clear");
     })->setEnabled(script->count());
    m->addAction(T("Import multiple file attachments"), this, [this] {
        const QStringList all = ask::openSeveral(this, studio, "files", T("Import"));
        if (all.isEmpty())
            return;
        studio.act("module/attach", { { "files", QJsonArray::fromStringList(all) } }, this);
        script->setCurrentRow(script->count() - 1);
    });
}

void MainWindow::menus()
{
    auto* project = menuBar()->addMenu(T("&Project"));
    project->setToolTipsVisible(true);
    project->addAction(actions["new"]);
    auto* models = project->addMenu(T("New from template"));
    const QJsonArray names = studio.fixed()["presets"].toArray();
    for (int i = 0; i < names.size(); i++)
        models->addAction(names[i].toString(), this, [this, i] { fromTemplate(i); });
    project->addAction(actions["open"]);
    auto* recent = project->addMenu(T("&Recent"));
    connect(recent, &QMenu::aboutToShow, this, [this, recent] {
        recent->clear();
        for (const QJsonValue v : studio.setting("recent").toArray())
            if (const QString p = v.toString(); QFileInfo::exists(p))
                recent->addAction(QDir::toNativeSeparators(p).replace('&', "&&"), this, [this, p] { open(p); });
        if (recent->isEmpty())
            recent->addAction(T("(empty)"))->setEnabled(false);
    });
    project->addActions({ actions["save"], actions["save-as"] });
    project->addAction(T("Project versions..."), this, [this] {
        studio.commit();
        const QString p = dialogs::versions(this, studio);
        if (!p.isEmpty())
            studio.act("versions/restore", { { "path", p } }, this);
    });
    project->addSeparator();
    project->addActions({ actions["create"], actions["simulate"] });
    project->addSeparator();
    project->addActions({ actions["undo"], actions["redo"] });
    project->addSeparator();
    project->addAction(actions["quit"]);

    auto* module = menuBar()->addMenu(T("&Module"));
    connect(module, &QMenu::aboutToShow, this, [this, module] {
        module->clear();
        moduleMenu(module);
    });
    moduleMenu(module);

    auto* view = menuBar()->addMenu(T("&View"));
    auto* home = view->addAction(QIcon(":/studio-home.svg"), T("Welcome"), this, &MainWindow::welcome);
    auto* light = view->addAction(T("Light studio theme"));
    light->setObjectName("light");
    light->setCheckable(true);
    light->setChecked(theme::isLight());
    connect(light, &QAction::toggled, this, [this](bool on) {
        studio.set("light", on);
        theme::apply(on);
        refresh();
    });
    view->addAction(T("Keyboard shortcuts..."), this, [this] {
        if (dialogs::shortcuts(this, studio))
            applyKeys();
    });
    view->addSeparator();
    for (auto* d : findChildren<QDockWidget*>())
        view->addAction(d->toggleViewAction());
    view->addAction(T("Default layout"), this, [this] {
        restoreState(layout);
        findChild<QSpinBox*>("zoom")->setValue(100);
    });

    auto* info = menuBar()->addMenu(T("&Info"));
    info->addAction(actions["preferences"]);
    info->addAction(T("Manual"), this, [this] {
        QJsonObject r;
        if (studio.ask(this, "manual", { }, r))
            openOutside(r["path"].toString());
    });
    info->addAction(T("&About"), this, [this] { dialogs::about(this, studio); });

    auto* bar = addToolBar("Rustine");
    bar->setObjectName("tools");
    bar->setMovable(false);
    bar->setContextMenuPolicy(Qt::PreventContextMenu);
    const auto tool = [&](const char* icon, const char* name, QAction* a) {
        auto* b = new QToolButton;
        b->setIcon(QIcon(icon));
        b->setText(T(name));
        b->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
        b->setIconSize({ 18, 18 });
        connect(b, &QToolButton::clicked, a, &QAction::trigger);
        bar->addWidget(b);
    };
    tool(":/studio-home.svg", "Welcome", home);
    tool(":/studio-new.svg", "New Project", actions["new"]);
    tool(":/studio-open.svg", "Open Project", actions["open"]);
    tool(":/studio-save.svg", "Save Project", actions["save"]);
    auto* space = new QWidget;
    space->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Preferred);
    bar->addWidget(space);
    auto* go = new QPushButton(T("Create Patch"));
    go->setObjectName("primary");
    go->setCursor(Qt::PointingHandCursor);
    connect(go, &QPushButton::clicked, this, &MainWindow::create);
    bar->addWidget(go);
}

void MainWindow::run(const QString& id)
{
    const int row = script->currentRow();
    if (id == "new") {
        if (saveIfNeeded())
            studio.act("new");
    } else if (id == "open") {
        chooseProject();
    } else if (id == "save" || id == "save-as") {
        save(id == "save-as");
    } else if (id == "create") {
        create();
    } else if (id == "simulate") {
        simulate();
    } else if (id == "quit") {
        close();
    } else if (id == "preferences") {
        dialogs::preferences(this, studio);
    } else if (id == "undo" || id == "redo") {
        studio.act(id == "undo" ? "undo" : "redo");
    } else if (id == "edit") {
        script->editAt(row);
    } else if (id == "remove") {
        script->remove(row);
    } else if (id == "copy") {
        const QString text = studio.get("module/copy", { { "row", row } })["text"].toString();
        if (!text.isEmpty())
            QGuiApplication::clipboard()->setText(text);
    } else if (id == "paste") {
        script->insert("module/paste", { { "text", QGuiApplication::clipboard()->text() } });
    } else if (id == "up" || id == "down") {
        script->move(row, row + (id == "up" ? -1 : 1));
    }
}

// ---------------------------------------------------------------- affichage

void MainWindow::refresh()
{
    const QJsonObject state = studio.get("state");
    setWindowTitle(QString("Rustine - %1%2").arg(state["name"].toString(), state["dirty"].toBool() ? " *" : ""));
    preview->refresh();
    look->refresh();
    script->show(state);
    output->show(state);
    showChecks(state);
    actions["undo"]->setEnabled(state["undo"].toBool());
    actions["redo"]->setEnabled(state["redo"].toBool());
    for (const char* id : { "edit", "remove", "copy", "up", "down" })
        actions[id]->setEnabled(script->count());
    for (const char* key : { "admin", "loader" })
        findChild<QCheckBox*>(key)->setChecked(state[key].toBool());
    recovery.start();
}

void MainWindow::showChecks(const QJsonObject& state)
{
    checks->clear();
    const auto add = [&](const QString& mark, const QColor& color, const QString& text) {
        auto* i = new QListWidgetItem(mark + "  " + text, checks);
        i->setForeground(color);
        static const QRegularExpression module("^#(\\d+) ");
        if (const auto m = module.match(text); m.hasMatch()) {
            i->setData(Module, m.captured(1).toInt() - 1);
            i->setToolTip(T("Double-click: edit this module"));
        }
        return i;
    };
    const QJsonArray errors = state["errors"].toArray();
    for (const auto& e : errors)
        add("✖", theme::bad(), e.toString());
    for (const auto& w : state["warnings"].toArray())
        add("⚠", theme::warning(), w.toString());
    if (errors.isEmpty())
        add("✔", theme::good(), T("Ready: the patch can be created (F9)."));
    for (const QJsonValue v : state["journal"].toArray()) {
        const QString sum = v["sha256"].toString();
        auto* i = add("💾", theme::colors().text, v["label"].toString() + (sum.isEmpty() ? "" : "\nEd25519    SHA-256  " + sum));
        i->setData(Path, v["path"].toString());
        i->setData(Sum, sum);
        i->setToolTip(T("Double-click: open its folder"));
    }
}

// ---------------------------------------------------------------- projet

void MainWindow::start(const QString& project)
{
    if (studio.get("recovery")["found"].toBool()) {
        if (ask::yes(this, T("An unsaved project was found. Restore it?"))) {
            studio.act("recovery/restore", { }, this);
            if (project.isEmpty())
                return;
        } else {
            studio.call("recovery/discard");
        }
    }
    if (!project.isEmpty())
        open(project);
    else if (studio.setting("welcome").toBool())
        welcome();
}

bool MainWindow::saveIfNeeded()
{
    studio.commit();
    if (!studio.get("state")["dirty"].toBool())
        return true;
    switch (ask::choose(this, T("Save changes on current project before close?"), { T("Yes"), T("No"), T("Cancel") })) {
    case 0:
        return save(false);
    case 1:
        studio.call("recovery/discard");
        recovery.stop();
        return true;
    default:
        return false;
    }
}

bool MainWindow::save(bool asNew)
{
    studio.commit();
    QString p = asNew ? QString() : studio.get("state")["path"].toString();
    if (p.isEmpty()) {
        p = ask::save(this, studio, "projects", T("Save"), studio.get("save/name")["name"].toString(), { }, T(projects));
        if (p.isEmpty())
            return false;
        if (QFileInfo(p).suffix().isEmpty()) {
            p += ".rustine"; // le sélecteur n'a demandé que pour le nom sans extension
            if (QFileInfo::exists(p) && !ask::yes(this, T("Replace %1?").arg(QFileInfo(p).fileName())))
                return false;
        }
    }
    return studio.act("save", { { "path", p } }, this);
}

void MainWindow::open(const QString& path)
{
    if (saveIfNeeded())
        studio.act("open", { { "path", path } }, this);
}

void MainWindow::chooseProject()
{
    const QString p = ask::open(this, studio, "projects", T("Open"), T(projects));
    if (!p.isEmpty())
        open(p);
}

void MainWindow::fromTemplate(int index)
{
    if (saveIfNeeded())
        studio.act("template", { { "index", index } });
}

void MainWindow::welcome()
{
    studio.commit();
    const auto chosen = dialogs::welcome(this, studio);
    if (chosen.what == dialogs::Choice::Recent)
        open(chosen.path);
    else if (chosen.what == dialogs::Choice::Template)
        fromTemplate(chosen.index);
    else if (chosen.what == dialogs::Choice::Open)
        chooseProject();
}

static QString joined(const QJsonValue& v)
{
    QStringList all;
    for (const auto& t : v.toArray())
        all << t.toString();
    return all.join('\n');
}

void MainWindow::create()
{
    studio.commit();
    const QJsonObject r = studio.get("create/review");
    if (!r["errors"].toArray().isEmpty())
        return ask::alert(this, joined(r["errors"]));
    if (!r["warnings"].toArray().isEmpty() && !ask::yes(this, joined(r["warnings"]) + T("\n\nCreate the patch anyway?")))
        return;
    const QString last = studio.setting("last_patch").toString(), project = studio.get("state")["path"].toString();
    if (studio.get("dir", { { "key", "patches" } })["path"].toString().isEmpty() && !(last.isEmpty() && project.isEmpty()))
        studio.call("settings/dir", { { "key", "patches" }, { "path", last.isEmpty() ? project : last } });
    const QString p = ask::save(this, studio, "patches", T("Create Patch"), last.isEmpty() ? "patch" : QFileInfo(last).fileName());
    QJsonObject plan;
    if (p.isEmpty() || !studio.ask(this, "create/plan", { { "path", p } }, plan))
        return;
    const QJsonArray old = plan["old"].toArray();
    if (!old.isEmpty() && !(old.size() == 1 && old[0] == p) && !ask::yes(this, T("Overwrite?\n") + joined(old)))
        return;
    studio.call("create", { { "path", p } });
    studio.wait(this);
    if (auto* journal = checks->findItems("💾", Qt::MatchStartsWith).value(0)) {
        checks->setCurrentItem(journal);
        checks->scrollToItem(journal);
    }
}

void MainWindow::simulate()
{
    studio.commit();
    const QJsonObject r = studio.get("simulate/review");
    if (!r["errors"].toArray().isEmpty())
        return ask::alert(this, joined(r["errors"]));
    const QString dir = ask::folder(this, studio, "simulate", T("Folder where the patch would be"));
    if (dir.isEmpty())
        return;
    const QString error = studio.get("simulate", { { "path", dir } })["error"].toString();
    if (!error.isEmpty())
        return ask::alert(this, error);
    studio.wait(this);
}

void MainWindow::closeEvent(QCloseEvent* e)
{
    if (!saveIfNeeded())
        return e->ignore();
    keepLayout();
    e->accept();
}
