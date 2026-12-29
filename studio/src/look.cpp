#include "look.h"
#include "ask.h"
#include "fields.h"
#include "lookdialogs.h"
#include <QCheckBox>
#include <QComboBox>
#include <QDesktopServices>
#include <QDir>
#include <QElapsedTimer>
#include <QFormLayout>
#include <QGroupBox>
#include <QLabel>
#include <QMenu>
#include <QSlider>
#include <QSpinBox>
#include <QToolButton>
#include <QUrl>

static const std::pair<const char*, const char*> colors[] = { { "accent", "Accent" }, { "text", "Text" }, { "label", "Labels" },
    { "panel", "Panels" }, { "top", "Background, top" }, { "bottom", "Background, bottom" } };
static const char* const pictures = "Images (*.ico *.png *.svg *.bmp *.jpg *.jpeg *.gif *.webp);;All files (*)";

static QPushButton* button(const char* name, QWidget* owner, const std::function<void()>& f)
{
    auto* b = new QPushButton(T(name));
    b->setObjectName(name);
    QObject::connect(b, &QPushButton::clicked, owner, f);
    return b;
}

LookPanel::LookPanel(Studio& s)
    : studio(s)
    , clock(new QElapsedTimer)
{
    clock->start();
    connect(this, &QObject::destroyed, [c = clock] { delete c; });
    auto* page = new QWidget;
    auto* all = new QVBoxLayout(page);
    all->setSpacing(8);
    const auto group = [&](const char* title) {
        auto* g = new QGroupBox(T(title));
        all->addWidget(g);
        return g;
    };
    all->addWidget(button("Layers...", this, [this] { looks::layers(window(), studio); }));
    all->addWidget(selection());
    presets(group("Ready-made looks"));
    settings(group("Look of the patcher window"));

    auto* palette = new QGridLayout(group("Colors"));
    for (int i = 0; i < 6; i++) {
        auto* b = new ColorButton(T(colors[i].second));
        connect(b, &ColorButton::picked, this, [this, i](double c) { send(colors[i].first, c); });
        loaders << [this, b, i] { b->setColor(skin[colors[i].first].toDouble()); };
        palette->addWidget(b, i / 2, i % 2);
    }
    auto* dropper = new QPushButton(T("Eyedropper"));
    auto* which = new QMenu(dropper);
    for (int i = 0; i < 6; i++)
        which->addAction(T(colors[i].second), this, [this, i] {
            studio.commit();
            studio.call("look/pick", { { "color", i } });
        });
    dropper->setMenu(which);
    palette->addWidget(dropper, 3, 0);
    palette->addWidget(button("Gradient...", this, [this] { looks::gradient(window(), studio); }), 3, 1);

    auto* images = new QFormLayout(group("Pictures"));
    images->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
    auto* row = new QHBoxLayout;
    for (const bool logo : { false, true }) {
        row->addWidget(button(logo ? "Logo..." : "Background...", this,
                           [this, logo] {
                               const QString p = ask::open(window(), studio, "images", T("Open"), T(pictures));
                               if (!p.isEmpty())
                                   studio.act("image", { { "path", p }, { "logo", logo } }, window());
                           }),
            1);
        auto* none = new QToolButton;
        none->setText("✖");
        none->setToolTip(T("Remove this picture"));
        connect(none, &QToolButton::clicked, this, [this, logo] { studio.act("image/remove", { { "logo", logo } }); });
        loaders << [this, none, logo] { none->setEnabled(state[logo ? "logo" : "background"].toBool()); };
        row->addWidget(none);
    }
    images->addRow(row);
    auto* light = slider(images, "Background brightness", "light");
    loaders << [this, light] { light->setEnabled(state["background"].toBool()); };
    auto* save = button("Export preset images...", this, [this] { exportPresets(); });
    save->setToolTip(T("Save all built-in backgrounds and logos as separate PNG files."));
    images->addRow(save);
    auto* weight = new QLabel;
    loaders << [this, weight] {
        weight->setVisible(state["kb"].toInt() > 0);
        weight->setText(T("Adds %1 KB to the patcher").arg(state["kb"].toInt()));
    };
    images->addRow(weight);

    auto* shown = new QHBoxLayout(group("Shown"));
    for (const auto& [name, key] : { std::pair("Title", "title"), std::pair("Fields", "fields"), std::pair("Scrolltext", "scroller") }) {
        auto* c = new QCheckBox(T(name));
        connect(c, &QCheckBox::clicked, this, [this, key](bool on) { send(key, QJsonObject { { "hidden", !on } }); });
        loaders << [this, c, key] { c->setChecked(!skin[key].toObject()["hidden"].toBool()); };
        shown->addWidget(c);
    }
    all->addStretch();

    setWidget(page);
    setWidgetResizable(true);
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    refresh();
    setMinimumWidth(page->minimumSizeHint().width() + 14);
    startTimer(120);
}

QGroupBox* LookPanel::selection()
{
    auto* g = new QGroupBox(T("Selection"));
    g->setObjectName("selection");
    loaders << [this, g] { g->setVisible(state["selected"].isObject()); };
    auto* all = new QGridLayout(g);
    auto* name = new QLabel;
    auto* locked = new QCheckBox(T("Locked"));
    locked->setObjectName("locked");
    connect(locked, &QCheckBox::clicked, this, [this] { studio.act("look/lock"); });
    all->addWidget(name, 0, 0, 1, 2);
    all->addWidget(locked, 0, 2, 1, 2);
    loaders << [this, name, locked] {
        const QJsonObject s = state["selected"].toObject();
        name->setText("<b>" + s["name"].toString().toHtmlEscaped() + "</b>");
        locked->setChecked(s["locked"].toBool());
    };
    static const char* const parts[] = { "X", "Y", "Width", "Height" };
    for (int i = 0; i < 4; i++) {
        auto* b = new QSpinBox;
        b->setObjectName(QString("area%1").arg(i));
        b->setRange(0, 1200);
        b->setKeyboardTracking(false);
        guardWheel(b);
        connect(b, &QSpinBox::valueChanged, this, [this, i](int v) {
            if (!loading)
                studio.act("look/area", { { "part", i }, { "value", v } });
        });
        loaders << [this, b, i] {
            const QJsonObject s = state["selected"].toObject();
            b->setValue(s["area"].toArray().at(i).toInt());
            b->setEnabled(!s["locked"].toBool());
        };
        all->addWidget(new QLabel(i < 2 ? QString(parts[i]) : T(parts[i])), 1 + i / 2, i % 2 * 2);
        all->addWidget(b, 1 + i / 2, i % 2 * 2 + 1);
    }
    auto* copy = button("Duplicate", this, [this] { studio.act("look/duplicate"); });
    loaders << [this, copy] { copy->setEnabled(state["canDuplicate"].toBool()); };
    all->addWidget(copy, 3, 0, 1, 2);
    auto* arrange = new QPushButton(T("Arrange"));
    auto* menu = new QMenu(arrange);
    for (const bool horizontal : { true, false }) {
        auto* axis = menu->addMenu(horizontal ? T("Horizontal") : T("Vertical"));
        const QStringList modes = horizontal ? QStringList { T("Left"), T("Center"), T("Right"), T("Distribute") }
                                             : QStringList { T("Top"), T("Center"), T("Bottom"), T("Distribute") };
        for (int mode = 0; mode < 4; mode++)
            axis->addAction(modes[mode], this,
                [this, horizontal, mode] { studio.act("look/arrange", { { "horizontal", horizontal }, { "mode", mode } }, window()); });
    }
    arrange->setMenu(menu);
    loaders << [this, arrange] { arrange->setEnabled(state["canArrange"].toBool()); };
    all->addWidget(arrange, 3, 2, 1, 2);
    all->addWidget(note("Ctrl+click to select multiple blocks."), 4, 0, 1, 4);
    return g;
}

void LookPanel::presets(QGroupBox* g)
{
    auto* grid = new QGridLayout(g);
    grid->setSpacing(2);
    const QJsonArray names = studio.fixed()["presets"].toArray();
    for (int i = 0; i < names.size(); i++) {
        auto* b = new QToolButton;
        b->setIconSize({ 92, 78 });
        b->setText(names[i].toString());
        b->setToolButtonStyle(Qt::ToolButtonTextUnderIcon);
        b->setAutoRaise(true);
        b->setCursor(Qt::PointingHandCursor);
        b->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
        connect(b, &QToolButton::clicked, this, [this, i] { studio.act("look/preset", { { "index", i } }); });
        grid->addWidget(b, i / 3, i % 3);
        thumbs << b;
    }
    auto* row = new QHBoxLayout;
    grid->addLayout(row, grid->rowCount(), 0, 1, 3);
    auto* mine = new QPushButton(T("My skins"));
    auto* menu = new QMenu(mine);
    connect(menu, &QMenu::aboutToShow, this, [this, menu] {
        menu->clear();
        menu->addAction(T("Skin gallery..."), this, [this] { looks::gallery(window(), studio); });
        menu->addSeparator();
        for (const QJsonValue v : studio.call("skins").toArray())
            menu->addAction(v["name"].toString().replace('&', "&&"), this, [this, p = v["path"].toString()] { openSkin(p); });
        menu->addSeparator();
        menu->addAction(T("Save this look..."), this, &LookPanel::saveSkin);
        menu->addAction(T("Open a skin..."), this,
            [this] { openSkin(ask::open(window(), studio, "skins", T("Open a skin..."), T("Skin") + " (*.rustineskin *.nopiskin)")); });
    });
    mine->setMenu(menu);
    row->addWidget(mine);
    for (const char* act : { "undo", "redo" }) {
        auto* b = button(*act == 'u' ? "Undo" : "Redo", this, [this, act] { studio.act(act); });
        loaders << [this, b, act] { b->setEnabled(studio.get("state")[act].toBool()); };
        row->addWidget(b);
    }
}

void LookPanel::settings(QGroupBox* g)
{
    auto* form = new QFormLayout(g);
    form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
    auto* size = new QHBoxLayout;
    QSpinBox* sides[2];
    for (int i = 0; i < 2; i++) {
        auto* b = sides[i] = new QSpinBox;
        b->setObjectName(i ? "height" : "width");
        b->setAccessibleName(i ? T("Height") : T("Width"));
        b->setRange(i ? 300 : 360, i ? 900 : 1200);
        b->setKeyboardTracking(false);
        guardWheel(b);
        if (i)
            size->addWidget(new QLabel("×"));
        size->addWidget(b, 1);
        loaders << [this, b, i] { b->setValue(skin[i ? "height" : "width"].toInt()); };
    }
    for (auto* b : sides)
        connect(b, &QSpinBox::valueChanged, this, [this, w = sides[0], h = sides[1]] {
            if (!loading)
                studio.act("look/size", { { "w", w->value() }, { "h", h->value() } });
        });
    form->addRow(T("Size"), size);
    choice(form, "Rendering", "modern", { { false, T("Retro") }, { true, T("Modern") } });
    spin(form, "Corner radius", "radius", 0, 18, " px", true);
    spin(form, "Shadow strength", "shadow", 0, 100, " %", true);
    spin(form, "Info padding", "padding", 4, 24, " px", true);
    spin(form, "Button spacing", "buttonGap", 0, 32, " px", true);

    auto* fonts = new QHBoxLayout;
    auto* font = button("Font library", this, [this] { looks::fonts(window(), studio); });
    auto* original = button("Default font", this, [this] { studio.act("look/default-font"); });
    loaders << [this, font, original] {
        const QString name = skin["fontName"].toString();
        font->setText(name.isEmpty() ? T("Font library") : font->fontMetrics().elidedText(name, Qt::ElideRight, 150).replace('&', "&&"));
        font->setEnabled(skin["modern"].toBool());
        original->setEnabled(skin["modern"].toBool() && state["font"].toBool());
    };
    fonts->addWidget(font, 1);
    fonts->addWidget(original);
    form->addRow(fonts);
    auto* more = new QHBoxLayout;
    auto* buttons = button("Customize buttons...", this, [this] { looks::buttons(window(), studio); });
    modernOnly << buttons;
    more->addWidget(buttons);
    more->addWidget(button("Progress bar...", this, [this] { looks::progress(window(), studio); }));
    form->addRow(more);

    QStringList effects;
    for (const auto& e : studio.fixed()["effects"].toArray())
        effects << T(e.toString().toUtf8());
    choice(form, "Background effect", "effect", numbered(effects));
    slider(form, "Panel opacity", "opacity");
    auto* bars = new QCheckBox(T("Light bars behind the title"));
    connect(bars, &QCheckBox::clicked, this, [this](bool on) { send("bars", on); });
    loaders << [this, bars] { bars->setChecked(skin["bars"].toBool()); };
    form->addRow(bars);
}

// ---------------------------------------------------------------- éléments

void LookPanel::spin(QFormLayout* form, const char* name, const char* key, int low, int high, const QString& unit, bool modern)
{
    auto* b = new QSpinBox;
    b->setObjectName(key);
    b->setRange(low, high);
    b->setSuffix(unit);
    b->setKeyboardTracking(false);
    guardWheel(b);
    form->addRow(T(name), b);
    if (modern)
        modernOnly << b << form->labelForField(b);
    connect(b, &QSpinBox::valueChanged, this, [this, key](int v) { send(key, v); });
    loaders << [this, b, key] { b->setValue(skin[key].toInt()); };
}

QWidget* LookPanel::slider(QFormLayout* form, const char* name, const char* key)
{
    auto* both = new QWidget;
    auto* row = new QHBoxLayout(both);
    row->setContentsMargins({ });
    auto* s = new QSlider(Qt::Horizontal);
    auto* b = new QSpinBox;
    b->setObjectName(key);
    s->setRange(0, 100);
    b->setRange(0, 100);
    b->setSuffix(" %");
    guardWheel(s);
    guardWheel(b);
    row->addWidget(s, 1);
    row->addWidget(b);
    form->addRow(T(name), both);
    connect(s, &QSlider::valueChanged, b, &QSpinBox::setValue);
    connect(b, &QSpinBox::valueChanged, this, [this, s, key](int v) {
        s->setValue(v);
        send(key, v);
    });
    loaders << [this, b, key] { b->setValue(skin[key].toInt()); };
    return both;
}

void LookPanel::choice(QFormLayout* form, const char* name, const char* key, const Choices& items)
{
    auto* c = new QComboBox;
    c->setObjectName(key);
    for (const auto& i : items)
        c->addItem(i.second, i.first.toVariant());
    guardWheel(c);
    form->addRow(T(name), c);
    connect(c, &QComboBox::currentIndexChanged, this, [this, c, key] { send(key, QJsonValue::fromVariant(c->currentData())); });
    loaders << [this, c, key] { c->setCurrentIndex(c->findData(skin[key].toVariant())); };
}

void LookPanel::send(const char* key, const QJsonValue& v)
{
    if (!loading)
        studio.act("look/set", { { "skin", QJsonObject { { key, v } } }, { "key", key } });
}

void LookPanel::refresh()
{
    loading = true;
    state = studio.get("look");
    skin = state["skin"].toObject();
    for (const auto& load : loaders)
        load();
    for (QWidget* w : modernOnly)
        w->setEnabled(skin["modern"].toBool());
    loading = false;
}

// Une miniature à la fois : moins de calcul.
void LookPanel::timerEvent(QTimerEvent*)
{
    if (!isVisible() || (!thumbs[turn]->icon().isNull() && !isActiveWindow()))
        return;
    do {
        auto* b = thumbs[turn];
        const double ratio = devicePixelRatioF();
        QImage image = studio.image(
            "preset", { { "index", turn }, { "time", clock->elapsed() / 1000.0 }, { "w", int(92 * ratio) }, { "h", int(78 * ratio) } });
        image.setDevicePixelRatio(ratio);
        b->setIcon(QPixmap::fromImage(image));
        turn = (turn + 1) % int(thumbs.size());
    } while (thumbs[turn]->icon().isNull());
}

// ---------------------------------------------------------------- fichiers

void LookPanel::openSkin(const QString& path)
{
    if (!path.isEmpty())
        studio.act("skin/open", { { "path", path } }, window());
}

void LookPanel::saveSkin()
{
    const QString folder = studio.fixed()["skins"].toString();
    QDir().mkpath(folder);
    studio.call("settings/dir", { { "key", "skins-saved" }, { "path", folder } });
    const QString p = ask::save(
        window(), studio, "skins-saved", T("Save this look..."), "skin.rustineskin", ".rustineskin", T("Skin") + " (*.rustineskin)");
    if (!p.isEmpty())
        studio.act("skin/save", { { "path", p } }, window());
}

void LookPanel::exportPresets()
{
    const QString p = ask::folder(window(), studio, "images", T("Export preset images..."));
    QJsonObject r;
    if (p.isEmpty())
        return;
    studio.call("presets/export", { { "path", p } });
    if (!studio.wait(window(), &r))
        return;
    const QString folder = r["folder"].toString();
    if (ask::choose(window(), T("PNG files saved in\n%1").arg(QDir::toNativeSeparators(folder)), { T("Open folder"), T("Close") }) == 0)
        QDesktopServices::openUrl(QUrl::fromLocalFile(folder));
}
