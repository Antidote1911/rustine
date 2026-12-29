#include "preview.h"
#include "studio.h"
#include <QApplication>
#include <QFontDatabase>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPainter>
#include <QPlainTextEdit>
#include <QPushButton>
#include <cmath>

constexpr int margin = 12; // les poignées de la fenêtre sont à l'extérieur
enum Text { Application, Caption, Url, Author, Date, ReleaseInfo, ScrollText, About };

Preview::Preview(Studio& s)
    : studio(s)
{
    setObjectName("preview");
    setAccessibleName(T("Patcher window"));
    setMouseTracking(true);
    setFocusPolicy(Qt::StrongFocus);
    clock.start();
    connect(&studio, &Studio::committing, this, &Preview::commit);
    refresh();
    startTimer(40);
}

QSize Preview::sizeHint() const { return (QSizeF(image.size()) * scale).toSize() + QSize(margin, margin); }

void Preview::draw() { image = studio.image("frame", { { "time", clock.elapsed() / 1000.0 } }); }

void Preview::decorate()
{
    QJsonObject at;
    if (mouse.x() >= 0)
        at = { { "x", mouse.x() }, { "y", mouse.y() } };
    decor = studio.get("look/decor", at);
    update();
}

void Preview::refresh()
{
    draw();
    setFixedSize(sizeHint());
    decorate();
}

void Preview::setZoom(double z)
{
    commit();
    scale = z;
    refresh();
}

void Preview::timerEvent(QTimerEvent*)
{
    static int turn = 0;
    if (!isVisible() || visibleRegion().isEmpty() || (!QApplication::activeWindow() && ++turn % 5))
        return;
    draw();
    update();
}

QRect Preview::scaled(const QJsonValue& v) const
{
    const QJsonArray a = v.toArray();
    return QRectF(a.at(0).toInt() * scale, a.at(1).toInt() * scale, a.at(2).toInt() * scale, a.at(3).toInt() * scale).toRect();
}

QPoint Preview::logical(QPointF p) const { return { int(std::floor(p.x() / scale)), int(std::floor(p.y() / scale)) }; }

void Preview::paintEvent(QPaintEvent*)
{
    QPainter p(this);
    const QRect window({ }, (QSizeF(image.size()) * scale).toSize());
    p.setRenderHint(QPainter::SmoothPixmapTransform, std::floor(scale) != scale);
    p.drawImage(window, image);
    p.setRenderHint(QPainter::SmoothPixmapTransform, false);

    QColor ink(QRgb(decor["ink"].toInt()));
    if (!editor && studio.setting("grid").toBool()) {
        ink.setAlphaF(0.38F);
        for (int y = 0; y < image.height(); y += 8)
            for (int x = 0; x < image.width(); x += 8)
                p.fillRect(QRectF(x * scale, y * scale, 1, 1), ink);
    }
    // Un texte vide montre son nom : on peut le remplir. Le titre vide s'affiche « Patch », et À propos a son bouton.
    ink.setAlphaF(0.47F);
    p.setPen(ink);
    for (const QJsonValue v : decor["fields"].toArray()) {
        const QJsonObject f = v.toObject();
        const int kind = f["kind"].toInt();
        if (kind == Caption || kind == About || !f["text"].toString().isEmpty())
            continue;
        const auto align = f["centered"].toBool() ? Qt::AlignCenter
            : f["lines"].toBool()                 ? Qt::AlignLeft | Qt::AlignTop
                                                  : Qt::AlignLeft | Qt::AlignVCenter;
        p.drawText(scaled(f["area"]).adjusted(8, 2, -4, 0), align, "+ " + f["name"].toString());
    }
    if (editor)
        return;

    const auto outline = [&](const QRect& r, bool dashed) { // lisible sur toute couleur
        p.setBrush(Qt::NoBrush);
        p.setPen(QPen(QColor(0, 0, 0, 160), 3));
        p.drawRect(r);
        p.setPen(QPen(Qt::white, 1, dashed ? Qt::DashLine : Qt::SolidLine));
        p.drawRect(r);
    };
    const auto handle = [&](QPoint c) {
        p.setPen(Qt::black);
        p.setBrush(Qt::white);
        p.drawRect(QRect(c.x() - 3, c.y() - 3, 6, 6));
    };
    if (decor["hover"].isArray())
        outline(scaled(decor["hover"]), true);
    for (const auto& r : decor["marked"].toArray())
        outline(scaled(r), false);
    if (const QJsonObject s = decor["selected"].toObject(); !s.isEmpty()) {
        const QRect r = scaled(s["area"]);
        outline(r, false);
        const int cx = r.center().x(), cy = r.center().y();
        for (const int x : { r.left(), cx, r.right() })
            for (const int y : { r.top(), cy, r.bottom() })
                if (x != cx || y != cy)
                    handle({ x, y });
        const QString name = s["name"].toString();
        const QSize size(p.fontMetrics().horizontalAdvance(name) + 10, p.fontMetrics().height() + 2);
        const int y = r.top() >= size.height() + 3 ? r.top() - size.height() - 3 : r.top() + 3;
        const QRect tag(QPoint(r.right() - size.width(), y), size); // à droite : les textes sont à gauche
        p.fillRect(tag, QColor(0, 0, 0, 190));
        p.setPen(Qt::white);
        p.drawText(tag, Qt::AlignCenter, name);
    }
    p.setPen(QColor(255, 80, 200));
    const QJsonArray guides = decor["guides"].toArray();
    for (const auto& x : guides.at(0).toArray())
        p.drawLine(QPointF(x.toInt() * scale, 0), QPointF(x.toInt() * scale, window.height()));
    for (const auto& y : guides.at(1).toArray())
        p.drawLine(QPointF(0, y.toInt() * scale), QPointF(window.width(), y.toInt() * scale));
    const int w = window.width(), h = window.height();
    for (const QPoint c : { QPoint(w + 5, h / 2), QPoint(w / 2, h + 5), QPoint(w + 5, h + 5) })
        handle(c);
    if (decor["sizing"].toBool()) {
        const QRect r(w / 2 - 55, h / 2 - 15, 110, 30);
        p.fillRect(r, QColor(0, 0, 0, 200));
        p.setPen(Qt::white);
        p.drawText(r, Qt::AlignCenter, QString("%1 × %2").arg(image.width()).arg(image.height()));
    }
}

// ---------------------------------------------------------------- souris et clavier

void Preview::after(const QJsonObject& r)
{
    if (r["changed"].toBool())
        emit studio.changed();
    if (r["edit"].isDouble())
        open(r["edit"].toInt());
}

void Preview::mousePressEvent(QMouseEvent* e)
{
    if (e->button() != Qt::LeftButton)
        return;
    commit();
    mouse = logical(e->position());
    after(studio.get("look/press", { { "x", mouse.x() }, { "y", mouse.y() }, { "add", bool(e->modifiers() & Qt::ControlModifier) } }));
    decorate();
    emit selectionChanged();
}

void Preview::mouseMoveEvent(QMouseEvent* e)
{
    mouse = logical(e->position());
    const QJsonObject r
        = studio.get("look/move", { { "x", mouse.x() }, { "y", mouse.y() }, { "snap", !(e->modifiers() & Qt::AltModifier) } });
    static const QHash<QString, Qt::CursorShape> shapes { { "cross", Qt::CrossCursor }, { "nwse", Qt::SizeFDiagCursor },
        { "nesw", Qt::SizeBDiagCursor }, { "horizontal", Qt::SizeHorCursor }, { "vertical", Qt::SizeVerCursor },
        { "text", Qt::IBeamCursor }, { "move", Qt::SizeAllCursor } };
    if (!(e->buttons() & Qt::LeftButton))
        setCursor(shapes.value(r["cursor"].toString(), Qt::ArrowCursor));
    if (r["moved"].toBool())
        refresh();
    else
        decorate();
}

void Preview::mouseReleaseEvent(QMouseEvent* e)
{
    if (e->button() != Qt::LeftButton)
        return;
    after(studio.get("look/release"));
    if (!editor)
        decorate();
}

void Preview::leaveEvent(QEvent*)
{
    mouse = { -1, -1 };
    decorate();
}

void Preview::keyPressEvent(QKeyEvent* e)
{
    const int n = e->modifiers() == Qt::ShiftModifier ? 10 : 1;
    const auto nudge = [&](int x, int y) { studio.act("look/nudge", { { "x", x * n }, { "y", y * n } }); };
    if (e->modifiers() & ~(Qt::ShiftModifier | Qt::KeypadModifier))
        return QWidget::keyPressEvent(e);
    switch (e->key()) {
    case Qt::Key_Left:
        return nudge(-1, 0);
    case Qt::Key_Right:
        return nudge(1, 0);
    case Qt::Key_Up:
        return nudge(0, -1);
    case Qt::Key_Down:
        return nudge(0, 1);
    case Qt::Key_Delete:
        studio.act("look/hide");
        return;
    case Qt::Key_Escape:
        studio.call("look/escape");
        refresh();
        emit selectionChanged();
        return;
    default:
        QWidget::keyPressEvent(e);
    }
}

// ---------------------------------------------------------------- saisie

void Preview::open(int field)
{
    commit();
    editing = studio.get("look/field", { { "index", field } });
    if (editing.isEmpty())
        return;
    const QString text = editing["text"].toString();
    const int kind = editing["kind"].toInt();
    const bool lines = editing["lines"].toBool(), centered = editing["centered"].toBool();
    QRect r = scaled(editing["area"]);
    if (kind == About) // le bouton est trop petit pour écrire dedans
        r = QRect(30, 60, width() - margin - 60, height() - margin - 120);
    if (lines) {
        auto* e = new QPlainTextEdit(text, this);
        e->moveCursor(QTextCursor::End);
        e->setToolTip(T("Ctrl+Enter: done   Esc: cancel"));
        e->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
        editor = e;
    } else {
        auto* e = new QLineEdit(text, this);
        e->setAlignment(centered ? Qt::AlignCenter : Qt::AlignLeft);
        e->setPlaceholderText(editing["name"].toString());
        e->setToolTip(T("Enter: done   Tab: next text   Esc: cancel"));
        e->selectAll();
        connect(e, &QLineEdit::returnPressed, this, &Preview::commit);
        const int h = std::max(r.height(), e->sizeHint().height());
        if (kind == ScrollText || r.height() < h)
            r = QRect(r.left(), r.center().y() - e->sizeHint().height() / 2, r.width(), e->sizeHint().height());
        r.setWidth(std::max(r.width(), 180));
        if (kind == Date) {
            auto* today = new QPushButton(T("today"), e);
            today->setFocusPolicy(Qt::NoFocus);
            today->setCursor(Qt::ArrowCursor);
            today->setStyleSheet("padding: 1px 6px;");
            const QSize size = today->sizeHint();
            today->setGeometry(r.width() - size.width() - 3, 3, size.width(), r.height() - 6);
            e->setTextMargins(0, 0, size.width(), 0);
            connect(today, &QPushButton::clicked, e, [this, e] { e->setText(studio.get("today")["text"].toString()); });
        }
        editor = e;
    }
    editor->setObjectName("text");
    editor->setCursor(Qt::IBeamCursor);
    editor->installEventFilter(this);
    editor->setGeometry(r);
    editor->show();
    editor->setFocus();
    update();
}

void Preview::closeEditor()
{
    if (QWidget* e = std::exchange(editor, nullptr)) {
        const bool focused = e->hasFocus();
        e->removeEventFilter(this);
        e->hide();
        e->deleteLater();
        if (focused)
            setFocus();
        update();
    }
}

void Preview::commit()
{
    if (!editor)
        return;
    const auto* line = qobject_cast<QLineEdit*>(editor);
    const QString text = line ? line->text() : qobject_cast<QPlainTextEdit*>(editor)->toPlainText();
    closeEditor();
    if (text != editing["text"].toString())
        studio.act("look/text", { { "kind", editing["kind"] }, { "text", text } });
}

bool Preview::eventFilter(QObject* o, QEvent* e)
{
    if (o != editor)
        return QWidget::eventFilter(o, e);
    if (e->type() == QEvent::FocusOut) {
        // Ni le menu du clic droit, ni un passage par une autre fenêtre ne terminent la saisie.
        const auto why = static_cast<QFocusEvent*>(e)->reason();
        if (why != Qt::PopupFocusReason && why != Qt::ActiveWindowFocusReason)
            QMetaObject::invokeMethod(
                this,
                [this, o] {
                    if (o == editor)
                        commit();
                },
                Qt::QueuedConnection);
    }
    if (e->type() == QEvent::ShortcutOverride && static_cast<QKeyEvent*>(e)->key() == Qt::Key_Escape) {
        e->accept();
        return true;
    }
    if (e->type() != QEvent::KeyPress)
        return false;
    const auto* k = static_cast<QKeyEvent*>(e);
    const bool back = k->key() == Qt::Key_Backtab;
    if (k->key() == Qt::Key_Escape) {
        closeEditor();
        return true;
    }
    if ((k->key() == Qt::Key_Return || k->key() == Qt::Key_Enter) && k->modifiers() & Qt::ControlModifier) {
        commit();
        return true;
    }
    if (!back && k->key() != Qt::Key_Tab)
        return false;
    const QJsonValue was = editing["kind"];
    commit(); // peut échanger le titre et l'application
    const int n = studio.get("look/fields")["count"].toInt();
    for (int i = 0; i < n; i++)
        if (studio.get("look/field", { { "index", i } })["kind"] == was) {
            open((i + (back ? n - 1 : 1)) % n);
            break;
        }
    return true;
}
