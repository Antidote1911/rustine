#include "fields.h"
#include "ask.h"
#include "theme.h"
#include <QButtonGroup>
#include <QCheckBox>
#include <QColorDialog>
#include <QComboBox>
#include <QContextMenuEvent>
#include <QDialogButtonBox>
#include <QFontDatabase>
#include <QFormLayout>
#include <QGroupBox>
#include <QHeaderView>
#include <QLabel>
#include <QLineEdit>
#include <QPainter>
#include <QPlainTextEdit>
#include <QRadioButton>
#include <QRegularExpressionValidator>
#include <QScrollArea>
#include <QShortcut>
#include <QSpinBox>
#include <QTableWidget>
#include <QWheelEvent>

class WheelGuard : public QObject {
public:
    using QObject::QObject;
    bool eventFilter(QObject* o, QEvent* e) override
    {
        if (e->type() == QEvent::Wheel && !static_cast<QWidget*>(o)->hasFocus()) {
            e->ignore();
            return true;
        }
        return false;
    }
};
void guardWheel(QWidget* w)
{
    static WheelGuard guard;
    w->setFocusPolicy(Qt::StrongFocus);
    w->installEventFilter(&guard);
}

QLabel* note(const char* english)
{
    auto* l = new QLabel(T(english));
    l->setWordWrap(true);
    l->setForegroundRole(QPalette::PlaceholderText);
    return l;
}

// ---------------------------------------------------------------- couleur

ColorButton::ColorButton(const QString& name, bool automatic, bool showName)
    : QPushButton(showName ? name : QString())
    , name(name)
    , automatic(automatic)
{
    setAccessibleName(name);
    setObjectName("color");
    setAutoDefault(false);
    if (automatic)
        setToolTip(T("Right-click to restore automatic color."));
    connect(this, &QPushButton::clicked, this, &ColorButton::choose);
    setColor(0);
}

void ColorButton::setColor(double c)
{
    value = c;
    QPixmap p(20, 20);
    p.fill(Qt::transparent);
    QPainter q(&p);
    q.setRenderHint(QPainter::Antialiasing);
    q.setPen(Qt::gray);
    if (c < autoColor)
        q.setBrush(QColor(QRgb(c)));
    q.drawRoundedRect(QRectF(0.5, 0.5, 19, 19), 3, 3);
    if (c >= autoColor)
        q.drawText(p.rect(), Qt::AlignCenter, "A");
    q.end();
    setIcon(p);
    setIconSize(p.size());
}

void ColorButton::choose()
{
    const double before = value;
    QColorDialog d(window());
    d.setWindowTitle(name);
    d.setOption(QColorDialog::DontUseNativeDialog);
    d.setCurrentColor(before < autoColor ? QColor(QRgb(before)) : palette().highlight().color()); // après l'option, qui recrée les champs
    connect(&d, &QColorDialog::currentColorChanged, this, [this](const QColor& c) {
        setColor(c.rgb() & 0xFFFFFF);
        emit picked(value);
    });
    const bool kept = d.exec();
    const double chosen = kept ? double(d.selectedColor().rgb() & 0xFFFFFF) : before;
    if (chosen != value || kept) {
        setColor(chosen);
        emit picked(value);
    }
}

void ColorButton::contextMenuEvent(QContextMenuEvent* e)
{
    if (!automatic)
        return QPushButton::contextMenuEvent(e);
    setColor(autoColor);
    emit picked(value);
}

// ---------------------------------------------------------------- formulaire

Choices numbered(const QStringList& names)
{
    Choices all;
    for (int i = 0; i < names.size(); i++)
        all << qMakePair(QJsonValue(i), names[i]);
    return all;
}

Form::Form(Studio& s, QWidget* window, const QString& title, const QJsonObject& data, int width, const char* save)
    : QDialog(window)
    , studio(s)
    , data(data)
{
    setWindowTitle(title);
    setMinimumWidth(width);
    auto* all = new QVBoxLayout(this);
    body = new QVBoxLayout;
    all->addLayout(body, 1);
    auto* box = new QDialogButtonBox;
    auto* ok = box->addButton(T(save), QDialogButtonBox::AcceptRole);
    ok->setObjectName("save");
    ok->setDefault(true);
    box->addButton(T("Cancel"), QDialogButtonBox::RejectRole)->setAutoDefault(false);
    connect(box, &QDialogButtonBox::accepted, this, &Form::accept);
    connect(box, &QDialogButtonBox::rejected, this, &QDialog::reject);
    all->addWidget(box);
}

QJsonObject Form::value() const
{
    QJsonObject o = data;
    for (const auto& save : savers)
        save(o);
    return o;
}

void Form::accept()
{
    if (accepting())
        QDialog::accept();
}

QLineEdit* Form::line(const char* key, const QString& hint)
{
    auto* e = new QLineEdit(data[key].toString());
    e->setObjectName(key);
    e->setPlaceholderText(hint);
    onSave([=](QJsonObject& o) { o[key] = e->text(); });
    return e;
}

QPlainTextEdit* Form::area(const char* key, int rows)
{
    auto* e = new QPlainTextEdit(data[key].toString());
    e->setObjectName(key);
    e->setTabChangesFocus(true);
    e->setMinimumHeight(rows * e->fontMetrics().lineSpacing() + 14);
    onSave([=](QJsonObject& o) { o[key] = e->toPlainText(); });
    return e;
}

QCheckBox* Form::check(const char* key, const char* name, const char* tip)
{
    auto* c = new QCheckBox(T(name));
    c->setObjectName(key);
    c->setChecked(data[key].toBool());
    if (tip)
        c->setToolTip(T(tip));
    onSave([=](QJsonObject& o) { o[key] = c->isChecked(); });
    return c;
}

QComboBox* Form::combo(const char* key, const Choices& items)
{
    auto* c = new QComboBox;
    c->setObjectName(key);
    guardWheel(c);
    int at = 0;
    for (const auto& i : items) {
        if (i.first == data[key])
            at = c->count();
        c->addItem(i.second, i.first.toVariant());
    }
    c->setCurrentIndex(at);
    onSave([=](QJsonObject& o) { o[key] = QJsonValue::fromVariant(c->currentData()); });
    return c;
}

QComboBox* Form::suggested(const char* key, const QStringList& items)
{
    auto* c = new QComboBox;
    c->setObjectName(key);
    guardWheel(c);
    c->setEditable(true);
    c->setInsertPolicy(QComboBox::NoInsert);
    c->addItems(items);
    c->setEditText(data[key].toString());
    onSave([=](QJsonObject& o) { o[key] = c->currentText(); });
    return c;
}

QSpinBox* Form::spin(const char* key, int low, int high, const QString& unit)
{
    auto* s = new QSpinBox;
    s->setObjectName(key);
    guardWheel(s);
    s->setRange(low, high);
    s->setSuffix(unit);
    s->setValue(data[key].toInt());
    onSave([=](QJsonObject& o) { o[key] = s->value(); });
    return s;
}

static QFont fixedFont() { return QFontDatabase::systemFont(QFontDatabase::FixedFont); }

QLineEdit* Form::hex(const char* key, bool zero, bool small)
{
    const quint64 v = small ? quint64(data[key].toDouble()) : data[key].toString().toULongLong(nullptr, 16);
    auto* e = new QLineEdit(v || zero ? QString("%1").arg(v, 8, 16, QChar('0')).toUpper() : QString());
    e->setObjectName(key);
    e->setFont(fixedFont());
    static const QRegularExpression digits("\\s*(0[xX])?[0-9a-fA-F]{0,16}\\s*"), few("\\s*(0[xX])?[0-9a-fA-F]{0,8}\\s*");
    e->setValidator(new QRegularExpressionValidator(small ? few : digits, e));
    onSave([=](QJsonObject& o) {
        const quint64 v = e->text().trimmed().toULongLong(nullptr, 16);
        o[key] = small ? QJsonValue(double(v)) : QJsonValue("0x" + QString::number(v, 16));
    });
    return e;
}

QWidget* Form::pattern(const char* key, QLineEdit** out)
{
    auto* both = new QWidget;
    auto* row = new QHBoxLayout(both);
    row->setContentsMargins({ });
    auto* e = line(key);
    e->setFont(fixedFont());
    auto* length = new QLabel;
    length->setMinimumWidth(length->fontMetrics().horizontalAdvance("0000"));
    length->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
    length->setToolTip(T("shows the pattern length - '?' means invalid pattern format"));
    const auto measure = [=, this] {
        const QJsonValue n = studio.get("pattern", { { "text", e->text() } })["length"];
        length->setText(n.isDouble() ? QString::number(n.toInt()) : e->text().trimmed().isEmpty() ? "0" : "?");
    };
    connect(e, &QLineEdit::textChanged, this, measure);
    measure();
    row->addWidget(e, 1);
    row->addWidget(length);
    both->setFocusProxy(e);
    if (out)
        *out = e;
    return both;
}

void Form::radio(const char* key, const Choices& items, QVBoxLayout* in)
{
    auto* all = new QButtonGroup(this);
    for (int i = 0; i < items.size(); i++) {
        auto* b = new QRadioButton(items[i].second);
        b->setObjectName(QString(key) + QString::number(i));
        b->setChecked(items[i].first == data[key]);
        all->addButton(b, i);
        in->addWidget(b);
    }
    onSave([=](QJsonObject& o) {
        if (all->checkedId() >= 0)
            o[key] = items[all->checkedId()].first;
    });
}

QVBoxLayout* Form::group(const char* title, QVBoxLayout* in)
{
    auto* g = new QGroupBox(T(title));
    (in ? in : body)->addWidget(g);
    return new QVBoxLayout(g);
}

QFormLayout* Form::rows(QVBoxLayout* in)
{
    auto* f = new QFormLayout;
    f->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
    (in ? in : body)->addLayout(f);
    return f;
}

QPushButton* Form::button(const char* name, std::function<void()> f)
{
    auto* b = new QPushButton(T(name));
    b->setAutoDefault(false);
    connect(b, &QPushButton::clicked, this, f);
    return b;
}

// ---------------------------------------------------------------- tableau

int row(const QTableWidget* t)
{
    const auto rows = t->selectionModel()->selectedRows();
    return rows.isEmpty() ? -1 : rows.first().row();
}

ListEditor::ListEditor(const QJsonArray& rows, const QJsonObject& fresh, const QStringList& columns, Text text, Edit edit)
    : all(rows)
    , fresh(fresh)
    , text(std::move(text))
    , editor(std::move(edit))
    , table(new QTableWidget(0, int(columns.size())))
{
    auto* page = new QVBoxLayout(this);
    page->setContentsMargins({ });
    table->setHorizontalHeaderLabels(columns);
    table->horizontalHeader()->setSectionResizeMode(QHeaderView::Interactive);
    table->horizontalHeader()->setStretchLastSection(true);
    table->horizontalHeader()->setHighlightSections(false);
    table->verticalHeader()->hide();
    table->setSelectionBehavior(QAbstractItemView::SelectRows);
    table->setEditTriggers(QAbstractItemView::NoEditTriggers);
    table->setTabKeyNavigation(false);
    table->setMinimumHeight(180);
    table->setWordWrap(false);
    page->addWidget(table, 1);
    connect(table, &QTableWidget::cellDoubleClicked, this, [this](int r) { this->edit(r); });

    auto* line = new QHBoxLayout;
    page->addLayout(line);
    const auto button = [&](const char* name, auto&& f) {
        auto* b = new QPushButton(T(name));
        b->setObjectName(QString("list") + QString(name).remove('&').remove(' '));
        b->setAutoDefault(false);
        connect(b, &QPushButton::clicked, this, f);
        line->addWidget(b);
    };
    const auto chosen = [this] {
        const int r = current();
        if (r < 0)
            ask::alert(window(), T("Select an item from table!"));
        return r;
    };
    const auto remove = [this] {
        QList<int> rows;
        for (const auto& i : table->selectionModel()->selectedRows())
            rows << i.row();
        std::sort(rows.rbegin(), rows.rend());
        for (int r : rows)
            all.removeAt(r);
        show(rows.isEmpty() ? -1 : std::min(rows.last(), int(all.size()) - 1));
    };
    button("&Add", [this] {
        QJsonObject e = this->fresh;
        if (editor(e)) {
            all.append(e);
            show(int(all.size()) - 1);
        }
    });
    button("&Edit", [this, chosen] {
        if (const int r = chosen(); r >= 0)
            this->edit(r);
    });
    button("&Remove", remove);
    button("Clear &List", [this] {
        all = { };
        show(-1);
    });
    line->addStretch();
    const auto shift = [this](int by) {
        const int r = current(), to = r + by;
        if (r < 0 || to < 0 || to >= all.size())
            return;
        const QJsonValue v = all[r];
        all.removeAt(r);
        all.insert(to, v);
        show(to);
    };
    button("&Up", [shift] { shift(-1); });
    button("&Down", [shift] { shift(1); });
    connect(new QShortcut(QKeySequence::Delete, table, nullptr, nullptr, Qt::WidgetShortcut), &QShortcut::activated, this, remove);
    show(all.isEmpty() ? -1 : 0);
    const int width = 760 / int(columns.size());
    for (int c = 0; c < columns.size(); c++)
        table->setColumnWidth(c, width);
}

int ListEditor::current() const { return row(table); }

void ListEditor::append(const QJsonArray& more)
{
    for (const auto& e : more)
        all.append(e);
    show(int(all.size()) - 1);
}

void ListEditor::edit(int r)
{
    QJsonObject e = all[r].toObject();
    if (editor(e)) {
        all[r] = e;
        show(r);
    }
}

void ListEditor::show(int select)
{
    table->setRowCount(int(all.size()));
    for (int r = 0; r < all.size(); r++)
        for (int c = 0; c < table->columnCount(); c++)
            table->setItem(r, c, new QTableWidgetItem(text(all[r].toObject(), c).simplified()));
    if (select >= 0)
        table->selectRow(select);
    else
        table->clearSelection();
}
