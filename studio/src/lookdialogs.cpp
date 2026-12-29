#include "lookdialogs.h"
#include "ask.h"
#include "fields.h"
#include <QCheckBox>
#include <QComboBox>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QFontDatabase>
#include <QFormLayout>
#include <QHeaderView>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QMouseEvent>
#include <QPainter>
#include <QScreen>
#include <QScrollArea>
#include <QSlider>
#include <QSpinBox>
#include <QTableWidget>
#include <QTimer>

namespace looks {
// Aperçu fixe d'une apparence.
class Sample : public QLabel {
public:
    Sample(Studio& s, QSize size)
        : studio(s)
        , most(size)
    {
        setObjectName("sample");
        setFixedSize(size);
        setAlignment(Qt::AlignCenter);
    }
    void show(QJsonObject what)
    {
        const double ratio = devicePixelRatioF();
        what["w"] = int(most.width() * ratio);
        what["h"] = int(most.height() * ratio);
        QImage image = studio.image("sample", what);
        image.setDevicePixelRatio(ratio);
        setPixmap(QPixmap::fromImage(image));
    }

private:
    Studio& studio;
    QSize most;
};

static QTableWidget* tableOf(const QStringList& columns, int height)
{
    auto* t = new QTableWidget(0, int(columns.size()));
    t->setHorizontalHeaderLabels(columns);
    t->horizontalHeader()->setSectionResizeMode(QHeaderView::Stretch);
    t->verticalHeader()->hide();
    t->setSelectionBehavior(QAbstractItemView::SelectRows);
    t->setSelectionMode(QAbstractItemView::SingleSelection);
    t->setEditTriggers(QAbstractItemView::NoEditTriggers);
    t->setMinimumHeight(height);
    return t;
}
static void cell(QTableWidget* t, int r, int c, const QString& text) { t->setItem(r, c, new QTableWidgetItem(text)); }

static void apply(Studio& s, const QJsonObject& skin) { s.act("look/set", { { "skin", skin }, { "key", "" } }); }

// ---------------------------------------------------------------- calques

void layers(QWidget* window, Studio& s)
{
    s.commit();
    const QJsonObject look = s.get("look");
    QJsonArray all = look["layers"].toArray(); // du premier plan au fond
    Form f(s, window, T("Layers..."), { }, 720);
    auto* both = new QHBoxLayout;
    f.body->addLayout(both);
    auto* left = new QVBoxLayout;
    both->addLayout(left);
    auto* sample = new Sample(s, { 420, 340 });
    both->addWidget(sample);
    left->addWidget(new QLabel(T("Front to back")));
    auto* table = tableOf({ T("Name"), QString() }, 230);
    left->addWidget(table, 1);
    auto *visible = new QCheckBox(T("Visible")), *locked = new QCheckBox(T("Locked"));
    auto* line = new QHBoxLayout;
    left->addLayout(line);
    line->addWidget(visible);
    line->addWidget(locked);
    QPushButton *up = nullptr, *down = nullptr;

    const auto now = [&] { return std::max(0, row(table)); };
    const auto select = [&] {
        const int i = now();
        const QJsonObject l = all[i].toObject();
        visible->setChecked(l["visible"].toBool());
        visible->setEnabled(!l["fixed"].toBool());
        locked->setChecked(l["locked"].toBool());
        up->setEnabled(i > 1); // les boutons restent devant
        down->setEnabled(i > 0 && i + 1 < all.size());
    };
    const auto show = [&](int r) {
        table->setRowCount(int(all.size()));
        for (int i = 0; i < all.size(); i++) {
            const QJsonObject l = all[i].toObject();
            cell(table, i, 0, l["name"].toString());
            cell(table, i, 1, !l["visible"].toBool() ? T("hidden") : l["locked"].toBool() ? T("Locked") : QString());
        }
        table->selectRow(r);
        select();
        sample->show({ { "layers", all } });
    };
    const auto change = [&](const char* key, const QJsonValue& v) {
        const int i = now();
        QJsonObject l = all[i].toObject();
        l[key] = v;
        all[i] = l;
        show(i);
    };
    const auto move = [&](int by) {
        const int i = now();
        const QJsonValue v = all[i];
        all.removeAt(i);
        all.insert(i + by, v);
        show(i + by);
    };
    auto* order = new QHBoxLayout;
    left->addLayout(order);
    order->addWidget(up = f.button("Move up", [&] { move(-1); }));
    order->addWidget(down = f.button("Move down", [&] { move(1); }));
    left->addWidget(f.button("Rename...", [&] {
        QString name = all[now()].toObject()["name"].toString();
        if (ask::name(&f, T("Rename..."), name))
            change("name", name);
    }));
    QObject::connect(visible, &QCheckBox::clicked, &f, [&](bool on) { change("visible", on); });
    QObject::connect(locked, &QCheckBox::clicked, &f, [&](bool on) { change("locked", on); });
    QObject::connect(table, &QTableWidget::itemSelectionChanged, &f, select);
    int first = 0;
    for (int i = 0; i < all.size(); i++)
        if (all[i].toObject()["id"] == look["selected"].toObject()["id"])
            first = i;
    show(first);
    if (f.exec())
        s.act("look/layers", { { "layers", all }, { "selected", all[now()].toObject()["id"] } });
}

// ---------------------------------------------------------------- dégradé

void gradient(QWidget* window, Studio& s)
{
    s.commit();
    const QJsonObject skin = s.get("look")["skin"].toObject();
    struct Stop {
        int position;
        QRgb color;
        int opacity;
    };
    QList<Stop> all { { 0, QRgb(skin["top"].toInt()), skin["startOpacity"].toInt() } }; // avec les deux bouts
    for (const QJsonValue v : skin["stops"].toArray())
        all << Stop { v["position"].toInt(), QRgb(v["color"].toInt()), v["opacity"].toInt() };
    all << Stop { 100, QRgb(skin["bottom"].toInt()), skin["endOpacity"].toInt() };

    Form f(s, window, T("Gradient..."), skin, 780);
    auto* both = new QHBoxLayout;
    f.body->addLayout(both);
    auto* sample = new Sample(s, { 440, 360 });
    both->addWidget(sample);
    auto* right = new QVBoxLayout;
    both->addLayout(right);
    auto* angle = f.spin("angle", 0, 359, "°");
    angle->setToolTip(T("0° left to right, 90° top to bottom"));
    f.rows(right)->addRow(T("Direction"), angle);
    auto* over = f.check("gradientOverImage", "Overlay on background image");
    right->addWidget(over);
    auto* table = tableOf({ T("Position"), T("Color"), T("Opacity") }, 150);
    right->addWidget(table, 1);
    auto *position = new QSpinBox, *opacity = new QSpinBox;
    auto* color = new ColorButton(T("Color"));
    QPushButton *add = nullptr, *remove = nullptr;
    bool loading = false;

    const auto result = [&] {
        QJsonArray stops;
        for (int i = 1; i + 1 < all.size(); i++)
            stops << QJsonObject { { "position", all[i].position }, { "color", double(all[i].color) }, { "opacity", all[i].opacity } };
        const QJsonObject v = f.value();
        return QJsonObject { { "top", double(all.first().color) }, { "startOpacity", all.first().opacity },
            { "bottom", double(all.last().color) }, { "endOpacity", all.last().opacity }, { "stops", stops }, { "angle", v["angle"] },
            { "gradientOverImage", v["gradientOverImage"] } };
    };
    const auto now = [&] { return std::max(0, row(table)); };
    const auto middle = [&](int i) { return i > 0 && i + 1 < all.size(); };
    const auto select = [&] {
        const int i = now();
        loading = true;
        position->setRange(middle(i) ? all[i - 1].position + 1 : 0, middle(i) ? all[i + 1].position - 1 : 100);
        position->setValue(all[i].position);
        position->setEnabled(middle(i));
        opacity->setValue(all[i].opacity);
        color->setColor(all[i].color);
        add->setEnabled(all.size() < 101);
        remove->setEnabled(middle(i));
        loading = false;
    };
    const auto show = [&](int r) {
        table->setRowCount(int(all.size()));
        for (int i = 0; i < all.size(); i++) {
            cell(table, i, 0, QString("%1 %").arg(all[i].position));
            cell(table, i, 1, QString("#%1").arg(all[i].color, 6, 16, QChar('0')).toUpper());
            cell(table, i, 2, QString("%1 %").arg(all[i].opacity));
        }
        table->selectRow(r);
        select();
        sample->show({ { "skin", result() } });
    };
    auto* line = new QHBoxLayout;
    right->addLayout(line);
    line->addWidget(add = f.button("Add stop", [&] {
        // Après cette ligne, ou au premier endroit assez large.
        const auto wide = [&](int i) { return all[i + 1].position - all[i].position >= 2; };
        int at = std::min(now(), int(all.size()) - 2);
        for (int i = 0; !wide(at) && i + 1 < all.size(); i++)
            if (wide(i))
                at = i;
        const Stop a = all[at], b = all[at + 1];
        const QRgb half
            = qRgb((qRed(a.color) + qRed(b.color)) / 2, (qGreen(a.color) + qGreen(b.color)) / 2, (qBlue(a.color) + qBlue(b.color)) / 2);
        all.insert(at + 1, { (a.position + b.position) / 2, half & 0xFFFFFF, (a.opacity + b.opacity) / 2 });
        show(at + 1);
    }));
    line->addWidget(remove = f.button("Remove", [&] {
        const int i = now();
        all.removeAt(i);
        show(i - 1);
    }));
    auto* rows = f.rows(right);
    for (auto* b : { position, opacity }) {
        b->setSuffix(" %");
        guardWheel(b);
    }
    opacity->setRange(0, 100);
    rows->addRow(T("Position"), position);
    rows->addRow(T("Opacity"), opacity);
    rows->addRow(color);
    const auto change = [&](auto&& set) {
        if (loading)
            return;
        const int i = now();
        set(all[i]);
        show(i);
    };
    QObject::connect(position, &QSpinBox::valueChanged, &f, [&](int v) { change([&](Stop& t) { t.position = v; }); });
    QObject::connect(opacity, &QSpinBox::valueChanged, &f, [&](int v) { change([&](Stop& t) { t.opacity = v; }); });
    QObject::connect(color, &ColorButton::picked, &f, [&](double c) { change([&](Stop& t) { t.color = QRgb(c); }); });
    QObject::connect(angle, &QSpinBox::valueChanged, &f, [&] { sample->show({ { "skin", result() } }); });
    QObject::connect(over, &QCheckBox::toggled, &f, [&] { sample->show({ { "skin", result() } }); });
    QObject::connect(table, &QTableWidget::itemSelectionChanged, &f, select);
    show(0);
    if (f.exec())
        apply(s, result());
}

// ---------------------------------------------------------------- boutons et barre

void buttons(QWidget* window, Studio& s)
{
    s.commit();
    static const char* const names[] = { "Patch", "Restore", "About", "Exit" };
    static const char* const keys[] = { "primary", "restore", "about", "exit" };
    QJsonObject skin;
    const QJsonObject all = s.get("look")["skin"].toObject();
    for (const char* k : keys)
        for (const QString& key : { QString(k), k + QString("States") })
            skin[key] = all[key];
    Form f(s, window, T("Customize buttons..."), { }, 900);
    auto* grid = new QGridLayout;
    f.body->addLayout(grid);
    int c = 1;
    for (const char* name : { "Label", "Icon", "Color", "Solid", "Width", "Height", "Hover", "Pressed", "Disabled" })
        grid->addWidget(new QLabel("<b>" + T(name) + "</b>"), 0, c++);
    const auto set = [&skin](const QString& part, const char* key, const QJsonValue& v) {
        QJsonObject o = skin[part].toObject();
        o[key] = v;
        skin[part] = o;
    };
    for (int i = 0; i < 4; i++) {
        const QString part = keys[i], states = part + "States", name = names[i];
        const QJsonObject b = skin[part].toObject();
        grid->addWidget(new QLabel(name), i + 1, 0);
        auto* label = new QLineEdit(b["label"].toString());
        label->setObjectName(part + "Label");
        label->setPlaceholderText(name);
        label->setMaxLength(40);
        QObject::connect(label, &QLineEdit::textChanged, &f, [=](const QString& t) { set(part, "label", t.trimmed()); });
        grid->addWidget(label, i + 1, 1);
        auto* icon = new QComboBox;
        icon->setObjectName(part + "Icon");
        icon->setAccessibleName(name + " " + T("Icon"));
        for (const char* t : { "", "▶", "■", "←", "→", "↑", "↓", "•", "♪", "+", "?", "×" })
            icon->addItem(t);
        icon->setCurrentText(b["icon"].toString());
        QObject::connect(icon, &QComboBox::currentTextChanged, &f, [=](const QString& t) { set(part, "icon", t); });
        grid->addWidget(icon, i + 1, 2);
        const auto color = [&](const QString& where, const char* key, const char* what, int column) {
            auto* e = new ColorButton(name + " " + T(what), true, false);
            e->setColor(skin[where].toObject()[key].toDouble());
            QObject::connect(e, &ColorButton::picked, &f, [=](double v) { set(where, key, v); });
            grid->addWidget(e, i + 1, column);
        };
        color(part, "color", "Color", 3);
        auto* solid = new QCheckBox;
        solid->setAccessibleName(name + " " + T("Solid"));
        solid->setChecked(b["solid"].toBool());
        QObject::connect(solid, &QCheckBox::toggled, &f, [=](bool on) { set(part, "solid", on); });
        grid->addWidget(solid, i + 1, 4, Qt::AlignCenter);
        for (const bool high : { false, true }) {
            const char* key = high ? "height" : "width";
            auto* n = new QSpinBox;
            n->setRange(0, high ? 900 : 1200);
            n->setSpecialValueText("Auto");
            n->setAccessibleName(name + " " + T(high ? "Height" : "Width"));
            n->setValue(b[key].toInt());
            QObject::connect(n, &QSpinBox::valueChanged, &f, [=](int v) { set(part, key, v); });
            grid->addWidget(n, i + 1, 5 + high);
        }
        color(states, "hover", "Hover", 7);
        color(states, "pressed", "Pressed", 8);
        color(states, "disabled", "Disabled", 9);
    }
    f.body->addWidget(note("Right-click to restore automatic color."));
    f.body->addWidget(note("Dimensions are limited to each button's space."));
    if (f.exec())
        apply(s, skin);
}

void progress(QWidget* window, Studio& s)
{
    s.commit();
    Form f(s, window, T("Progress bar..."), s.get("look")["skin"].toObject()["progress"].toObject(), 800);
    auto* both = new QHBoxLayout;
    f.body->addLayout(both);
    auto* left = new QVBoxLayout;
    both->addLayout(left, 1);
    auto* sample = new Sample(s, { 420, 340 });
    both->addWidget(sample);
    auto* shown = new QCheckBox(T("Show the progress bar"));
    shown->setChecked(!f.data["hidden"].toBool());
    f.onSave([=](QJsonObject& o) { o["hidden"] = !shown->isChecked(); });
    left->addWidget(shown);
    auto* rows = f.rows(left);
    QList<QComboBox*> lists { f.combo("top", { { false, T("Bottom") }, { true, T("Top") } }),
        f.combo("style", numbered({ T("Solid"), T("Striped"), T("Segments") })),
        f.combo("text", numbered({ T("Nothing"), T("Operation"), T("Percentage"), T("Operation and percentage") })) };
    rows->addRow(T("Position"), lists[0]);
    rows->addRow(T("Style"), lists[1]);
    rows->addRow(T("Text"), lists[2]);
    auto* height = f.spin("height", 2, 24, " px");
    rows->addRow(T("Height"), height);
    const auto follow = [&] { sample->show({ { "skin", QJsonObject { { "progress", f.value() } } }, { "progress", true } }); };
    for (const auto& [key, name] : { std::pair("fill", "Fill"), std::pair("track", "Track") }) {
        auto* b = new ColorButton(T(name), true);
        b->setColor(f.data[key].toDouble());
        f.onSave([b, key = key](QJsonObject& o) { o[key] = b->color(); });
        QObject::connect(b, &ColorButton::picked, &f, follow);
        rows->addRow(T(name), b);
    }
    left->addWidget(
        note("The bar appears in the Log tab while the patch runs. If the panel is too small, its text is hidden first, then the bar."));
    left->addStretch();
    QObject::connect(shown, &QCheckBox::toggled, &f, follow);
    for (auto* c : lists)
        QObject::connect(c, &QComboBox::currentIndexChanged, &f, follow);
    QObject::connect(height, &QSpinBox::valueChanged, &f, follow);
    follow();
    if (f.exec())
        apply(s, { { "progress", f.value() } });
}

// ---------------------------------------------------------------- polices

void fonts(QWidget* window, Studio& s)
{
    s.commit();
    const QJsonObject skin = s.get("look")["skin"].toObject(), known = s.get("fonts");
    QStringList families;
    for (const auto& n : known["families"].toArray())
        families << n.toString();
    Form f(s, window, T("Font library"), { }, 640);
    auto* rows = f.rows();
    auto* source = new QComboBox;
    source->addItem(T("Installed fonts"), QString());
    for (const auto& p : known["files"].toArray())
        source->addItem(QFileInfo(p.toString()).fileName(), p.toString());
    source->setCurrentIndex(std::max(0, source->findData(known["file"].toString())));
    rows->addRow(T("Source"), source);

    auto* family = new QWidget; // la liste se réduit pendant la recherche
    auto* column = new QVBoxLayout(family);
    column->setContentsMargins({ });
    auto* search = new QLineEdit;
    search->setPlaceholderText(T("Search..."));
    search->setClearButtonEnabled(true);
    auto* list = new QListWidget;
    list->setObjectName("families");
    list->setFixedHeight(120);
    list->addItems(families);
    list->setCurrentRow(std::max(0, int(families.indexOf(known["family"].toString()))));
    column->addWidget(search);
    column->addWidget(list);
    rows->addRow(T("Family"), family);
    auto* size = new QSpinBox;
    size->setRange(8, 16);
    size->setSuffix(" px");
    size->setValue(skin["fontSize"].toInt());
    rows->addRow(T("Size"), size);
    auto* weight = new QSlider(Qt::Horizontal);
    auto* shownWeight = new QLabel;
    weight->setRange(1, 9);
    weight->setValue(skin["fontWeight"].toInt() / 100);
    auto* both = new QHBoxLayout;
    both->addWidget(weight, 1);
    both->addWidget(shownWeight);
    rows->addRow(T("Weight"), both);
    auto* line = new QHBoxLayout;
    f.body->addLayout(line);
    auto* sample = new Sample(s, { 600, 340 });
    auto* status = new QLabel;
    status->setObjectName("status");
    bool good = false;

    QTimer later; // glisser le curseur ne dessine pas chaque étape
    later.setSingleShot(true);
    later.setInterval(60);
    const auto draw = [&] {
        const QString name = s.get("font/bake",
                                  { { "file", source->currentData().toString() },
                                      { "family", list->currentItem() ? list->currentItem()->text() : QString() },
                                      { "size", size->value() }, { "weight", weight->value() * 100 } })["name"]
                                 .toString();
        good = !name.isEmpty();
        status->setText(good ? name : T("Choose a font with Latin characters."));
        if (good)
            sample->show({ { "font", true } });
        else
            sample->clear();
    };
    QObject::connect(&later, &QTimer::timeout, &f, draw);
    auto* remove = f.button("Remove from library", [&] { source->removeItem(source->currentIndex()); });
    const auto follow = [&] {
        family->setEnabled(source->currentIndex() == 0);
        remove->setEnabled(source->currentIndex() > 0);
        shownWeight->setText(QString::number(weight->value() * 100));
        later.start();
    };
    line->addWidget(f.button("Import font...", [&] {
        const QString p = ask::open(&f, s, "fonts", T("Import font..."), "OpenType / TrueType (*.otf *.ttf *.OTF *.TTF)");
        if (p.isEmpty())
            return;
        if (source->findData(p) < 0)
            source->addItem(QFileInfo(p).fileName(), p);
        source->setCurrentIndex(source->findData(p));
    }));
    line->addWidget(remove);
    line->addStretch();
    f.body->addWidget(sample, 0, Qt::AlignCenter);
    f.body->addWidget(status);
    QObject::connect(source, &QComboBox::currentIndexChanged, &f, follow);
    QObject::connect(list, &QListWidget::currentRowChanged, &f, follow);
    QObject::connect(size, &QSpinBox::valueChanged, &f, follow);
    QObject::connect(weight, &QSlider::valueChanged, &f, follow);
    QObject::connect(search, &QLineEdit::textChanged, &f, [&](const QString& t) {
        for (int i = 0; i < list->count(); i++)
            list->item(i)->setHidden(!list->item(i)->text().contains(t.trimmed(), Qt::CaseInsensitive));
    });
    follow();
    f.accepting = [&] {
        later.stop();
        draw();
        if (!good)
            ask::alert(&f, T("Choose a font with Latin characters."));
        return good;
    };
    if (!f.exec())
        return;
    QJsonArray files;
    for (int i = 1; i < source->count(); i++)
        files << source->itemData(i).toString();
    s.act("font/apply", { { "files", files } });
}

// ---------------------------------------------------------------- galerie

void gallery(QWidget* window, Studio& s)
{
    s.commit();
    enum Role { Key = Qt::UserRole, Name, Modern };
    Form f(s, window, T("Skin gallery..."), { }, 880, "Apply");
    auto* line = new QHBoxLayout;
    f.body->addLayout(line);
    auto* search = new QLineEdit;
    search->setPlaceholderText(T("Search skins..."));
    search->setClearButtonEnabled(true);
    auto* category = new QComboBox;
    auto* favorites = new QCheckBox(T("Favorites"));
    line->addWidget(search, 1);
    line->addWidget(category);
    line->addWidget(favorites);
    auto* list = new QListWidget;
    list->setObjectName("cards");
    list->setViewMode(QListView::IconMode);
    list->setResizeMode(QListView::Adjust);
    list->setMovement(QListView::Static);
    list->setIconSize({ 184, 128 });
    list->setGridSize({ 204, 162 });
    list->setMinimumHeight(500);
    f.body->addWidget(list, 1);

    const auto tagOf = [&](const QString& key) { return s.setting("categories")[key].toString(); };
    const auto filter = [&] {
        const QString group = category->currentData().toString(), wanted = search->text().trimmed();
        const QJsonArray liked = s.setting("favorites").toArray();
        for (int i = 0; i < list->count(); i++) {
            auto* c = list->item(i);
            const QString key = c->data(Key).toString(), tag = tagOf(key);
            const bool builtin = key.startsWith("preset:"), modern = c->data(Modern).toBool(), favorite = liked.contains(key);
            const bool in = group.isEmpty() || (group == "builtin" && builtin) || (group == "local" && !builtin)
                || (group == "modern" && modern) || (group == "retro" && !modern) || (group.startsWith("tag:") && group.mid(4) == tag);
            c->setText((favorite ? "★ " : "") + c->data(Name).toString());
            c->setHidden(!in || (favorites->isChecked() && !favorite)
                || !(c->data(Name).toString() + ' ' + tag).contains(wanted, Qt::CaseInsensitive));
        }
        if (list->currentItem() && list->currentItem()->isHidden())
            list->setCurrentItem(nullptr);
    };
    const auto categories = [&] {
        const QString was = category->currentData().toString();
        const QSignalBlocker quiet(category);
        category->clear();
        category->addItem(T("All categories"), "");
        category->addItem(T("Built-in"), "builtin");
        category->addItem(T("My skins"), "local");
        category->addItem(T("Modern"), "modern");
        category->addItem(T("Retro"), "retro");
        QStringList tags;
        for (const QJsonValue t : s.setting("categories").toObject())
            tags << t.toString();
        tags.removeDuplicates();
        tags.sort();
        for (const QString& t : std::as_const(tags))
            category->addItem(t, "tag:" + t);
        category->setCurrentIndex(std::max(0, category->findData(was)));
    };
    const auto load = [&](const QString& key) {
        list->clear();
        const double ratio = f.devicePixelRatioF();
        for (const QJsonValue v : s.call("gallery").toArray()) {
            auto* c = new QListWidgetItem(v["name"].toString());
            c->setData(Key, v["key"].toString());
            c->setData(Name, v["name"].toString());
            c->setData(Modern, v["modern"].toBool());
            QImage image = s.image("card", { { "key", v["key"] }, { "w", int(184 * ratio) }, { "h", int(128 * ratio) } });
            image.setDevicePixelRatio(ratio);
            c->setIcon(QPixmap::fromImage(image));
            list->addItem(c);
            if (v["key"] == key)
                list->setCurrentItem(c);
        }
        filter();
    };
    const auto current = [&] { return list->currentItem() ? list->currentItem()->data(Key).toString() : QString(); };

    auto* actions = new QHBoxLayout;
    f.body->addLayout(actions);
    actions->addWidget(f.button("Import...", [&] {
        const QString p = ask::open(&f, s, "skins", T("Import..."), T("Skin") + " (*.rustineskin *.nopiskin)");
        QJsonObject r;
        if (p.isEmpty() || !s.ask(&f, "gallery/import", { { "path", p } }, r))
            return;
        search->clear();
        category->setCurrentIndex(0);
        favorites->setChecked(false);
        load(r["key"].toString());
    }));
    auto* rename = f.button("Rename...", [&] {
        QString name = list->currentItem()->data(Name).toString();
        QJsonObject r;
        if (ask::name(&f, T("Rename..."), name) && !name.isEmpty()
            && s.ask(&f, "gallery/rename", { { "key", current() }, { "name", name } }, r))
            load(r["key"].toString());
    });
    auto* favorite = f.button("Favorite", [&] {
        QJsonArray liked = s.setting("favorites").toArray();
        bool had = false;
        for (qsizetype i = liked.size(); i-- > 0;)
            if (liked[i] == current()) {
                liked.removeAt(i);
                had = true;
            }
        if (!had)
            liked << current();
        s.set("favorites", liked);
        filter();
    });
    favorite->setText("★ " + T("Favorite"));
    favorite->setCheckable(true);
    auto* classify = f.button("Category...", [&] {
        QString tag = tagOf(current());
        if (!ask::name(&f, T("Category..."), tag))
            return;
        QJsonObject tags = s.setting("categories").toObject();
        if (tag.isEmpty())
            tags.remove(current());
        else
            tags[current()] = tag.left(40);
        s.set("categories", tags);
        categories();
        filter();
    });
    for (auto* b : { rename, favorite, classify })
        actions->addWidget(b);
    actions->addStretch();
    const auto follow = [&] {
        const QString key = current();
        rename->setEnabled(!key.isEmpty() && !key.startsWith("preset:"));
        favorite->setEnabled(!key.isEmpty());
        classify->setEnabled(!key.isEmpty());
        favorite->setChecked(!key.isEmpty() && s.setting("favorites").toArray().contains(key));
        f.findChild<QPushButton*>("save")->setEnabled(!key.isEmpty());
    };
    QObject::connect(list, &QListWidget::itemSelectionChanged, &f, follow);
    QObject::connect(list, &QListWidget::itemDoubleClicked, &f, &Form::accept);
    QObject::connect(search, &QLineEdit::textChanged, &f, filter);
    QObject::connect(favorites, &QCheckBox::toggled, &f, filter);
    QObject::connect(category, &QComboBox::currentIndexChanged, &f, filter);
    categories();
    load({ });
    follow();
    f.accepting = [&] { return !current().isEmpty(); };
    if (f.exec())
        s.act("gallery/apply", { { "key", current() } }, window);
}

// ---------------------------------------------------------------- essai

class DemoView : public QWidget {
public:
    DemoView(Studio& s, QDialog* d)
        : studio(s)
        , dialog(d)
    {
        setMouseTracking(true);
        clock.start();
        timerEvent(nullptr);
        setFixedSize(image.size());
        startTimer(40);
    }

protected:
    void timerEvent(QTimerEvent*) override
    {
        image = studio.image("demo", { { "time", clock.elapsed() / 1000.0 } });
        update();
    }
    void paintEvent(QPaintEvent*) override { QPainter(this).drawImage(0, 0, image); }
    void mouseMoveEvent(QMouseEvent* e) override { send(e->position(), 0); }
    void mousePressEvent(QMouseEvent* e) override
    {
        if (e->button() == Qt::LeftButton)
            send(e->position(), 1);
    }
    void mouseReleaseEvent(QMouseEvent* e) override
    {
        if (e->button() == Qt::LeftButton)
            send(e->position(), 2);
    }
    void leaveEvent(QEvent*) override { send({ -1, -1 }, 0); }

private:
    void send(QPointF p, int event)
    {
        if (!studio.get("demo/pointer", { { "x", int(p.x()) }, { "y", int(p.y()) }, { "event", event } })["stay"].toBool())
            dialog->accept();
    }
    Studio& studio;
    QDialog* dialog;
    QElapsedTimer clock;
    QImage image;
};

void demo(QWidget* window, Studio& s)
{
    s.commit();
    s.call("demo");
    QDialog d(window);
    d.setObjectName("demo");
    d.setWindowTitle(T("Preview only. No files will be changed."));
    auto* all = new QVBoxLayout(&d);
    auto* line = new QHBoxLayout;
    all->addLayout(line);
    auto* language = new QComboBox;
    language->addItems({ T("System language"), "English", "Français", "Deutsch", "Español" });
    auto* disabled = new QCheckBox(T("Preview disabled buttons"));
    line->addWidget(new QLabel(T("Preview language")));
    line->addWidget(language);
    line->addStretch();
    line->addWidget(disabled);
    const auto set = [&] { s.call("demo/set", { { "language", language->currentIndex() }, { "disabled", disabled->isChecked() } }); };
    QObject::connect(language, &QComboBox::currentIndexChanged, &d, set);
    QObject::connect(disabled, &QCheckBox::toggled, &d, set);
    auto* view = new DemoView(s, &d);
    auto* area = new QScrollArea;
    area->setWidget(view);
    area->setAlignment(Qt::AlignCenter);
    const QSize most = window->screen()->availableSize() - QSize(80, 190);
    area->setMinimumSize((view->size() + QSize(2, 2)).boundedTo(most));
    all->addWidget(area, 1);
    auto* close = new QPushButton(T("Close"));
    QObject::connect(close, &QPushButton::clicked, &d, &QDialog::accept);
    all->addWidget(close, 0, Qt::AlignCenter);
    d.exec();
    s.call("demo/close");
}
}
