#include "script.h"
#include "forms.h"
#include "studio.h"
#include "theme.h"
#include <QContextMenuEvent>
#include <QDrag>
#include <QMenu>
#include <QMimeData>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QStyledItemDelegate>

enum Role { About = Qt::UserRole, Mark };
constexpr double lane = 9;

// Titre, détail en gris, corbeille, et à gauche les sauts.
class ModuleDelegate : public QStyledItemDelegate {
public:
    explicit ModuleDelegate(Script* s)
        : QStyledItemDelegate(s)
        , script(s)
    {
    }
    QSize sizeHint(const QStyleOptionViewItem& o, const QModelIndex&) const override { return { 100, 2 * o.fontMetrics.height() + 12 }; }
    static QRect trash(const QRect& r) { return { r.right() - 26, r.center().y() - 8, 16, 16 }; }

    void paint(QPainter* p, const QStyleOptionViewItem& o, const QModelIndex& i) const override
    {
        const auto& c = theme::colors();
        const bool over = o.state & QStyle::State_MouseOver;
        p->save();
        if (o.state & QStyle::State_Selected)
            p->fillRect(o.rect, c.selected);
        else if (over)
            p->fillRect(o.rect, c.faint);
        p->setPen(c.line);
        p->drawLine(o.rect.bottomLeft(), o.rect.bottomRight());
        const int edge = script->lanes ? int(10 + script->lanes * lane) : 0;
        const int h = o.fontMetrics.height(), left = o.rect.left() + edge;
        const QRect line(left + 32, o.rect.top() + 5, o.rect.right() - 34 - left - 32, h);
        p->setPen(c.text);
        p->drawText(QRect(left + 8, line.top(), 24, h), Qt::AlignLeft, QString::number(i.row() + 1));
        p->drawText(line, Qt::AlignLeft, o.fontMetrics.elidedText(i.data().toString(), Qt::ElideRight, line.width()));
        if (const int mark = i.data(Mark).toInt()) {
            p->setPen(mark == 2 ? theme::bad() : theme::warning());
            p->drawText(QRect(left + 8, line.top() + h, 24, h), Qt::AlignLeft, mark == 2 ? "✖" : "⚠");
        }
        p->setPen(c.weak);
        p->drawText(line.translated(0, h), Qt::AlignLeft, o.fontMetrics.elidedText(i.data(About).toString(), Qt::ElideRight, line.width()));
        static const QPixmap picture(":/trash.png");
        p->setOpacity(over ? 1 : 0.5);
        p->setRenderHint(QPainter::SmoothPixmapTransform);
        p->drawPixmap(trash(o.rect), picture);
        p->setOpacity(1);
        drawJumps(p, o.rect, i.row(), left);
        p->restore();
    }
    // Un trait par couloir, du départ (sous le milieu de la ligne) à la flèche (au-dessus).
    void drawJumps(QPainter* p, const QRect& r, int row, double edge) const
    {
        p->setRenderHint(QPainter::Antialiasing);
        const double top = r.top(), bottom = r.bottom() + 1, middle = (top + bottom) / 2;
        for (const QJsonValue v : script->jumps) {
            const QJsonObject j = v.toObject();
            const int from = j["from"].toInt(), to = j["to"].toInt();
            if (row < std::min(from, to) || row > std::max(from, to))
                continue;
            static const QColor colors[] { 0xD8574F, 0x3FA35B, 0x2FA8C8 };
            const QColor color = colors[j["when"].toInt() % 3];
            const double x = edge - 7.5 - j["lane"].toInt() * lane;
            const bool down = to > from;
            p->setPen(QPen(color, 1.5));
            p->setBrush(color);
            const auto head = [&](QPointF tip, QPointF back, QPointF side) {
                p->setPen(Qt::NoPen);
                p->drawPolygon(QPolygonF { tip, tip + back + side, tip + back - side });
            };
            if (row == from) {
                const double y = middle + 5;
                p->drawLine(QPointF(edge, y), QPointF(x, y));
                p->drawLine(QPointF(x, y), QPointF(x, down ? bottom : top));
                p->drawEllipse(QPointF(edge - 1, y), 1.5, 1.5);
            } else if (row == to) {
                const double y = middle - 5;
                p->drawLine(QPointF(x, down ? top : bottom), QPointF(x, y));
                p->drawLine(QPointF(x, y), QPointF(edge - 4, y));
                head({ edge, y }, { -5, 0 }, { 0, 3.5 });
            } else {
                p->drawLine(QPointF(x, top), QPointF(x, bottom));
            }
            if (row + 1 == script->count() && to >= script->count())
                head({ x, bottom }, { 0, -5 }, { 3.5, 0 }); // vers la fin du patch : la flèche sort par le bas
        }
    }
    bool editorEvent(QEvent* e, QAbstractItemModel*, const QStyleOptionViewItem& o, const QModelIndex& i) override
    {
        if (e->type() != QEvent::MouseButtonRelease && e->type() != QEvent::MouseButtonPress && e->type() != QEvent::MouseButtonDblClick)
            return false;
        const auto* mouse = static_cast<QMouseEvent*>(e);
        if (mouse->button() != Qt::LeftButton || !trash(o.rect).adjusted(-4, -4, 4, 4).contains(mouse->position().toPoint()))
            return false;
        if (e->type() == QEvent::MouseButtonRelease)
            QMetaObject::invokeMethod(script, [s = script, row = i.row()] { s->remove(row); }, Qt::QueuedConnection);
        return true;
    }

private:
    Script* script;
};

Script::Script(Studio& s)
    : studio(s)
{
    setObjectName("script");
    setItemDelegate(new ModuleDelegate(this));
    setMouseTracking(true);
    setDragDropMode(InternalMove);
    setVerticalScrollMode(ScrollPerPixel);
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    connect(this, &QListWidget::doubleClicked, this, [this](const QModelIndex& i) {
        const QPoint at = viewport()->mapFromGlobal(QCursor::pos());
        if (!ModuleDelegate::trash(visualRect(i)).adjusted(-4, -4, 4, 4).contains(at))
            editAt(i.row());
    });
}

void Script::show(const QJsonObject& state)
{
    const QJsonArray all = state["modules"].toArray();
    const int was = std::max(0, currentRow());
    jumps = state["jumps"].toArray();
    lanes = 0;
    for (const auto& j : jumps)
        lanes = std::max(lanes, j.toObject()["lane"].toInt() + 1);
    while (count() > all.size())
        delete takeItem(count() - 1);
    while (count() < all.size())
        addItem(new QListWidgetItem);
    for (int i = 0; i < all.size(); i++) {
        const QJsonObject m = all[i].toObject();
        const QString about = m["about"].toString();
        item(i)->setText(m["title"].toString());
        item(i)->setData(About, about.simplified());
        item(i)->setData(Mark, m["mark"].toInt());
        item(i)->setToolTip(about);
    }
    setCurrentRow(std::min(was, count() - 1));
    viewport()->update();
}

void Script::fillAddMenu(QMenu* m)
{
    const QJsonArray names = studio.fixed()["modules"].toArray();
    for (int i = 0; i < names.size(); i++) // se règle ensuite, par un double-clic
        m->addAction(T(names[i].toString().toUtf8()), this, [this, i] { insert("module/new", { { "index", i } }); });
}

void Script::insert(const char* command, QJsonObject arguments)
{
    QJsonObject r;
    if (currentRow() >= 0)
        arguments["row"] = currentRow();
    if (studio.act(command, arguments, window(), &r) && r["row"].isDouble())
        setCurrentRow(r["row"].toInt());
    setFocus();
}

void Script::editAt(int row)
{
    if (row < 0 || row >= count())
        return;
    setCurrentRow(row);
    editModule(window(), studio, row);
}

void Script::remove(int row)
{
    if (row < 0 || row >= count())
        return;
    const int kept = currentRow() - (row < currentRow()); // la ligne choisie le reste
    studio.act("module/remove", { { "row", row } });
    setCurrentRow(std::min(kept, count() - 1));
}

void Script::move(int from, int to)
{
    if (from < 0 || to < 0 || from >= count() || to >= count() || from == to)
        return;
    studio.act("module/move", { { "from", from }, { "to", to } });
    setCurrentRow(to);
}

void Script::startDrag(Qt::DropActions)
{
    // La liste est redessinée depuis le projet : Qt ne doit rien déplacer lui-même.
    auto* d = new QDrag(this);
    d->setMimeData(model()->mimeData(selectedIndexes()));
    d->exec(Qt::MoveAction);
}

void Script::dropEvent(QDropEvent* e)
{
    if (e->source() != this)
        return;
    const QModelIndex at = indexAt(e->position().toPoint());
    int gap = count();
    if (at.isValid())
        gap = at.row() + (e->position().y() > visualRect(at).center().y());
    const int from = currentRow();
    e->accept();
    setState(NoState);
    QMetaObject::invokeMethod(this, [=, this] { move(from, gap > from ? gap - 1 : gap); }, Qt::QueuedConnection);
}

void Script::contextMenuEvent(QContextMenuEvent* e)
{
    if (auto* i = itemAt(e->pos()))
        setCurrentItem(i);
    emit menuAsked(e->globalPos());
}
