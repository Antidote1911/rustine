// Le studio entier, sans écran : les vraies fenêtres, la vraie souris et le vrai moteur.
#include "ask.h"
#include "dialogs.h"
#include "fields.h"
#include "forms.h"
#include "look.h"
#include "lookdialogs.h"
#include "mainwindow.h"
#include "preview.h"
#include "script.h"
#include "theme.h"
#include <QApplication>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QFile>
#include <QGroupBox>
#include <QKeySequenceEdit>
#include <QLabel>
#include <QListWidget>
#include <QMenu>
#include <QMessageBox>
#include <QPlainTextEdit>
#include <QSignalSpy>
#include <QSlider>
#include <QSpinBox>
#include <QTableView>
#include <QTableWidget>
#include <QTemporaryDir>
#include <QTest>
#include <QToolButton>

static const QString modules = QFINDTESTDATA("modules.rustine");

// Un studio neuf, avec ses propres réglages.
struct Bench {
    QTemporaryDir dir;
    Studio studio;
    std::unique_ptr<MainWindow> window;

    explicit Bench(const QString& project = { }, bool french = false)
        : studio(dir.path())
    {
        studio.set("french", french);
        studio.set("welcome", false);
        window = std::make_unique<MainWindow>(studio);
        window->show();
        QTest::qWait(20);
        if (!project.isEmpty())
            window->open(project);
    }
    QString path(const char* name) const { return dir.filePath(name); }
    QString write(const char* name, const QByteArray& data) const
    {
        QFile f(path(name));
        if (f.open(QIODevice::WriteOnly))
            f.write(data);
        return path(name);
    }
    QJsonObject state() { return studio.get("state"); }
    QJsonObject skin() { return studio.get("look")["skin"].toObject(); }
    template <class T> T* find(const char* name) { return window->findChild<T*>(name); }
    Preview* preview() { return find<Preview>("preview"); }
    Script* script() { return find<Script>("script"); }
    QString text(int kind)
    {
        for (int i = 0; i < studio.get("look/fields")["count"].toInt(); i++)
            if (const QJsonObject f = studio.get("look/field", { { "index", i } }); f["kind"] == kind)
                return f["text"].toString();
        return { };
    }
    QPoint place(int kind)
    {
        for (int i = 0; i < studio.get("look/fields")["count"].toInt(); i++)
            if (const QJsonObject f = studio.get("look/field", { { "index", i } }); f["kind"] == kind) {
                const QJsonArray a = f["area"].toArray();
                return { a.at(0).toInt() + a.at(2).toInt() / 2, a.at(1).toInt() + a.at(3).toInt() / 2 };
            }
        return { };
    }
    void click(QPoint p, Qt::KeyboardModifiers m = { }) { QTest::mouseClick(preview(), Qt::LeftButton, m, p); }
    void drag(QPoint from, QPoint to, Qt::KeyboardModifiers m = Qt::AltModifier)
    {
        auto* w = preview();
        QTest::mousePress(w, Qt::LeftButton, { }, from);
        for (int k = 1; k <= 4; k++) {
            const QPoint at = from + (to - from) * k / 4;
            QMouseEvent move(QEvent::MouseMove, at, w->mapToGlobal(at), Qt::NoButton, Qt::LeftButton, m);
            QApplication::sendEvent(w, &move);
        }
        QTest::mouseRelease(w, Qt::LeftButton, { }, to);
    }
};

// Agit dans les dialogues modaux, l'un après l'autre : chaque étape reçoit celui du dessus.
class Steps : public QObject {
public:
    using Step = std::function<void(QDialog*)>;
    explicit Steps(QList<Step> steps)
        : steps(std::move(steps))
    {
        stack << this;
        connect(&timer, &QTimer::timeout, this, &Steps::next);
        timer.start(15);
    }
    ~Steps() override
    {
        stack.removeLast();
        if (!steps.isEmpty())
            QTest::qFail("un dialogue attendu ne s'est pas ouvert", __FILE__, __LINE__);
    }

private:
    void next()
    {
        auto* d = qobject_cast<QDialog*>(QApplication::activeModalWidget());
        // Une étape peut ouvrir elle-même un dialogue, que la suivante traite, ou d'autres Steps.
        if (!d || !d->isVisible() || stack.last() != this || handled.contains(d))
            return;
        if (steps.isEmpty()) {
            const auto* m = qobject_cast<QMessageBox*>(d);
            QTest::qFail(qPrintable("dialogue inattendu : " + (m ? m->text() : d->windowTitle())), __FILE__, __LINE__);
            d->reject();
            return;
        }
        handled << d;
        // Hors du minuteur : il ne sonne pas pendant sa propre réaction, donc pas dans un dialogue ouvert par l'étape.
        QMetaObject::invokeMethod(
            this,
            [d, step = steps.takeFirst()] {
                step(d);
                handled.removeOne(d);
            },
            Qt::QueuedConnection);
    }
    static inline QList<Steps*> stack;
    static inline QList<QDialog*> handled;
    QList<Step> steps;
    QTimer timer;
};
static void save(QDialog* d) { QTest::mouseClick(d->findChild<QPushButton*>("save"), Qt::LeftButton); }
static void cancel(QDialog* d) { d->reject(); }
static Steps::Step answer(int button)
{
    return [button](QDialog* d) {
        auto* m = qobject_cast<QMessageBox*>(d);
        if (!m)
            return QTest::qFail(qPrintable("pas une question : " + d->windowTitle()), __FILE__, __LINE__);
        QTest::mouseClick(m->buttons().value(button), Qt::LeftButton);
    };
}
static QPushButton* button(QWidget* in, const QString& text)
{
    for (auto* b : in->findChildren<QPushButton*>())
        if (b->text() == text)
            return b;
    return nullptr;
}

class StudioTests : public QObject {
    Q_OBJECT
private slots:
    void cleanup() { QVERIFY2(ask::scripted.empty(), "un sélecteur de fichiers ne s'est pas ouvert"); }

    void everyFormKeepsItsModule()
    {
        Bench b(modules);
        const int count = b.script()->count();
        QCOMPARE(count, 19);
        for (int i = 0; i < count; i++) {
            const Steps steps({ save });
            b.script()->editAt(i);
            QVERIFY2(!b.state()["dirty"].toBool(), qPrintable(QString("%1 %2").arg(i).arg(b.script()->item(i)->text())));
        }
    }

    void everyNewModuleOpensAndCancels()
    {
        Bench b;
        const auto kinds = b.studio.fixed()["modules"].toArray().size();
        QCOMPARE(kinds, 18);
        for (int i = 0; i < kinds; i++) {
            b.script()->insert("module/new", { { "index", i } });
            QCOMPARE(b.script()->count(), 1);
            const QString before = b.studio.get("module/copy", { { "row", 0 } })["text"].toString();
            const Steps steps({ cancel });
            b.script()->editAt(0);
            QCOMPARE(b.studio.get("module/copy", { { "row", 0 } })["text"].toString(), before);
            b.script()->remove(0);
        }
    }

    void scriptList()
    {
        Bench b(modules);
        auto* list = b.script();
        list->setFocus();
        list->setCurrentRow(0);
        const QString first = list->item(0)->text(), second = list->item(1)->text();
        QTest::keyClick(list, Qt::Key_Down, Qt::AltModifier);
        QCOMPARE(list->item(1)->text(), first);
        QCOMPARE(list->currentRow(), 1);
        QTest::keyClick(b.window.get(), Qt::Key_Z, Qt::ControlModifier);
        QCOMPARE(list->item(0)->text(), first);
        list->setCurrentRow(0);
        QTest::keyClick(list, Qt::Key_C, Qt::ControlModifier);
        list->setCurrentRow(1);
        QTest::keyClick(list, Qt::Key_V, Qt::ControlModifier);
        QCOMPARE(list->count(), 20);
        QCOMPARE(list->currentRow(), 2);
        QCOMPARE(list->item(2)->text(), first);
        QCOMPARE(list->item(1)->text(), second);
        QTest::keyClick(list, Qt::Key_Delete);
        QCOMPARE(list->count(), 19);
        // la corbeille, sans changer la ligne choisie
        list->setCurrentRow(1);
        const QRect r = list->visualRect(list->model()->index(0, 0));
        QTest::mouseMove(list->viewport(), r.center());
        QTest::mouseClick(list->viewport(), Qt::LeftButton, { }, QPoint(r.right() - 18, r.center().y()));
        QTRY_COMPARE(list->count(), 18);
        QCOMPARE(list->item(0)->text(), second);
        QTest::keyClick(b.window.get(), Qt::Key_Z, Qt::ControlModifier);
        QCOMPARE(list->count(), 19);
    }

    void jumpsFollowTheirTarget()
    {
        Bench b;
        auto* list = b.script();
        for (int i = 0; i < 3; i++)
            list->insert("module/new", { { "index", 13 } }); // [Message]
        list->setCurrentRow(0);
        list->insert("module/new", { { "index", 8 } }); // [Événement], en deuxième
        {
            const Steps steps({ [](QDialog* d) {
                d->findChild<QAbstractButton*>("stop1")->click();
                auto* to = d->findChild<QComboBox*>("to");
                to->setCurrentIndex(to->findData(3));
                save(d);
            } });
            list->editAt(1);
        }
        QCOMPARE(list->jumps.size(), 1);
        QCOMPARE(list->jumps.at(0).toObject()["to"].toInt(), 3);
        list->move(3, 0);
        QCOMPARE(list->jumps.at(0).toObject()["from"].toInt(), 2);
        QCOMPARE(list->jumps.at(0).toObject()["to"].toInt(), 0);
    }

    void textEntries()
    {
        Bench b;
        b.script()->insert("module/new", { { "index", 5 } });
        const Steps steps({ [](QDialog* d) {
            d->findChild<QLineEdit*>("target")->setText("c.ini");
            const Steps entry({ [](QDialog* e) {
                                   save(e); // rien à chercher : refusé
                               },
                answer(0),
                [](QDialog* e) {
                    e->findChild<QPlainTextEdit*>("find")->setPlainText("a");
                    e->findChild<QPlainTextEdit*>("replace")->setPlainText("b");
                    save(e);
                } });
            d->findChild<QPushButton*>("listAdd")->click();
            save(d);
        } });
        b.script()->editAt(0);
        QVERIFY(b.studio.get("module/copy", { { "row", 0 } })["text"].toString().contains("c.ini"));
        QVERIFY(b.state()["errors"].toArray().isEmpty());
    }

    void offsetTable()
    {
        Bench b;
        const QString before = b.write("a.bin", "abcdef"), after = b.write("b.bin", "abXdeY");
        b.script()->insert("module/new", { { "index", 3 } });
        const Steps steps({ [&](QDialog* d) {
            auto* table = d->findChild<QTableView*>("offsets");
            d->findChild<QLineEdit*>("original")->setText(before);
            d->findChild<QLineEdit*>("patched")->setText(after);
            button(d, "Co&mpare")->click();
            QCOMPARE(table->model()->rowCount(), 2);
            QCOMPARE(d->findChild<QLineEdit*>("target")->text(), QString("a.bin"));
            QCOMPARE(table->model()->index(1, 2).data().toString(), QString("59"));
            table->selectRow(0);
            QCOMPARE(d->findChild<QLineEdit*>("offset")->text(), QString("00000002"));
            d->findChild<QLineEdit*>("newByte")->setText("7A");
            button(d, "&Edit")->click();
            QCOMPARE(table->model()->index(0, 2).data().toString(), QString("7A"));
            button(d, "&Down")->click();
            QCOMPARE(table->model()->index(1, 2).data().toString(), QString("7A"));
            button(d, "&Remove")->click();
            QCOMPARE(table->model()->rowCount(), 1);
            save(d);
        } });
        b.script()->editAt(0);
        QVERIFY(b.script()->item(0)->data(Qt::UserRole).toString().contains("a.bin"));
    }

    void attachments()
    {
        Bench b;
        const QString file = b.write("notes.txt", "bonjour");
        QDir(b.dir.path()).mkpath("lang/empty");
        b.write("lang/fr.txt", "fr");
        b.script()->insert("module/new", { { "index", 7 } });
        {
            const Steps steps({ [&](QDialog* d) {
                ask::scripted = { { file } };
                button(d, "&load")->click();
                QCOMPARE(d->findChild<QLineEdit*>("name")->text(), QString("notes.txt"));
                d->findChild<QLineEdit*>("sub")->setText("docs");
                auto* to = d->findChild<QComboBox*>("to");
                to->setCurrentIndex(to->findData(0)); // chemin libre : le sous-dossier rejoint le nom
                QCOMPARE(d->findChild<QLineEdit*>("name")->text(), QString("docs/notes.txt"));
                save(d);
            } });
            b.script()->editAt(0);
        }
        QVERIFY(b.script()->item(0)->data(Qt::UserRole).toString().contains("docs/notes.txt"));
        b.script()->insert("module/new", { { "index", 17 } });
        const Steps steps({ [&](QDialog* d) {
            ask::scripted = { { b.path("lang") } };
            button(d, "&load a folder")->click();
            QCOMPARE(d->findChild<QTableWidget*>("files")->rowCount(), 2);
            save(d);
        } });
        b.script()->editAt(1);
        QVERIFY(b.state()["errors"].toArray().isEmpty());
    }

    void writingInThePreview()
    {
        Bench b;
        b.click(b.place(3)); // l'auteur
        auto* e = b.find<QLineEdit>("text");
        QVERIFY(e && e->hasSelectedText() == !e->text().isEmpty());
        QTest::keyClicks(e, "Alice Martin");
        // sélection d'une partie à la souris
        const int y = e->height() / 2, x = 8 + e->fontMetrics().horizontalAdvance(e->text());
        QTest::mousePress(e, Qt::LeftButton, { }, QPoint(x, y));
        QMouseEvent move(QEvent::MouseMove, QPoint(x - 30, y), e->mapToGlobal(QPoint(x - 30, y)), Qt::NoButton, Qt::LeftButton, { });
        QApplication::sendEvent(e, &move);
        QTest::mouseRelease(e, Qt::LeftButton, { }, QPoint(x - 30, y));
        QVERIFY(e->selectedText().size() > 0 && e->selectedText().size() < 12);
        QCOMPARE(b.find<QLineEdit>("text"), e);
        // coller depuis le système
        e->selectAll();
        QGuiApplication::clipboard()->setText("https://example.org/a");
        QTest::keyClick(e, Qt::Key_V, Qt::ControlModifier);
        QTest::keyClick(e, Qt::Key_Return);
        QCOMPARE(b.text(3), QString("https://example.org/a"));
        // Tab passe au suivant ; Échap abandonne
        b.click(b.place(2));
        const auto editor = [&]() -> QLineEdit* {
            for (auto* l : b.window->findChildren<QLineEdit*>("text"))
                if (l->isVisible())
                    return l;
            return nullptr;
        };
        QTest::keyClicks(editor(), "u");
        QTest::keyClick(editor(), Qt::Key_Tab);
        QCOMPARE(b.text(2), QString("u"));
        QVERIFY(editor());
        QTest::keyClicks(editor(), "zz");
        QTest::keyClick(editor(), Qt::Key_Escape);
        QVERIFY(!editor());
        QCOMPARE(b.text(3), QString("https://example.org/a"));
        // une action du menu garde d'abord la saisie
        b.click(b.place(2));
        QTest::keyClicks(editor(), "garde");
        b.script()->insert("module/new", { { "index", 13 } });
        QCOMPARE(b.text(2), QString("garde"));
        // aujourd'hui
        b.click(b.place(4));
        editor()->clear();
        editor()->findChild<QPushButton*>()->click();
        QVERIFY(editor()->text().contains(QString::number(QDate::currentDate().year())));
    }

    void movingBlocks()
    {
        Bench b;
        const auto area = [&](const char* name) { return b.skin()[name].toObject(); };
        const auto before = area("info");
        const QPoint middle(before["x"].toInt() + 200, before["y"].toInt() + 120);
        b.click(middle);
        if (auto* e = b.find<QPlainTextEdit>("text"))
            QTest::keyClick(e, Qt::Key_Escape);
        QTest::qWait(1);
        QVERIFY(b.window->findChild<QGroupBox*>("selection")->isVisibleTo(b.window.get()));
        b.drag(middle, middle + QPoint(0, 20));
        QCOMPARE(area("info")["y"].toInt(), before["y"].toInt() + 20);
        QTest::keyClick(b.preview(), Qt::Key_Up, Qt::ShiftModifier);
        QCOMPARE(area("info")["y"].toInt(), before["y"].toInt() + 10);
        QTest::keyClick(b.window.get(), Qt::Key_Z, Qt::ControlModifier);
        QCOMPARE(area("info")["y"].toInt(), before["y"].toInt() + 20);
        QTest::keyClick(b.window.get(), Qt::Key_Z, Qt::ControlModifier);
        QCOMPARE(area("info"), before);
        // le bord droit l'étire
        const QPoint edge(before["x"].toInt() + before["w"].toInt() - 1, middle.y());
        b.drag(edge, edge - QPoint(60, 0));
        QCOMPARE(area("info")["w"].toInt(), before["w"].toInt() - 60);
        // verrouillé, il ne bouge plus
        b.find<QCheckBox>("locked")->click();
        b.drag(middle, middle + QPoint(0, 20));
        QCOMPARE(area("info")["y"], before["y"]);
        // la poignée du coin change la fenêtre ; Suppr masque un bloc
        const int w = b.skin()["width"].toInt(), h = b.skin()["height"].toInt();
        b.drag({ w + 5, h + 5 }, { w + 65, h + 45 });
        QCOMPARE(b.skin()["width"].toInt(), w + 60);
        QCOMPARE(b.skin()["height"].toInt(), h + 40);
        b.studio.call("look/select", { { "layer", 0 } });
        QTest::keyClick(b.preview(), Qt::Key_Delete);
        QVERIFY(area("title")["hidden"].toBool());
    }

    void lookPanel()
    {
        Bench b;
        b.find<QSpinBox>("opacity")->setValue(33);
        QCOMPARE(b.skin()["opacity"].toInt(), 33);
        b.find<QComboBox>("modern")->setCurrentIndex(1);
        QVERIFY(b.skin()["modern"].toBool());
        b.find<QSpinBox>("radius")->setValue(9);
        QCOMPARE(b.skin()["radius"].toInt(), 9);
        b.find<QSpinBox>("width")->setValue(700);
        QCOMPARE(b.skin()["width"].toInt(), 700);
        QCOMPARE(b.skin()["opacity"].toInt(), 33);
        // la pipette prend la couleur vue
        b.studio.call("look/pick", { { "color", 0 } });
        const double accent = b.skin()["accent"].toDouble();
        b.click({ 3, b.skin()["height"].toInt() / 2 });
        QVERIFY(b.skin()["accent"].toDouble() != accent);
        for (int i = 0; i < 9; i++) {
            QVERIFY(b.studio.act("look/preset", { { "index", i } }));
            QVERIFY(!b.studio.image("frame").isNull());
        }
        for (int i = 0; i < 9; i++)
            b.studio.act("undo");
        QCOMPARE(b.skin()["radius"].toInt(), 9);
    }

    void lookDialogs()
    {
        Bench b;
        b.studio.act("look/preset", { { "index", 5 } }); // avec des images
        auto* w = b.window.get();
        const QJsonObject before = b.skin();
        const auto kept = [&](void (*dialog)(QWidget*, Studio&)) {
            const Steps steps({ save });
            dialog(w, b.studio);
            return b.skin() == before;
        };
        QVERIFY(kept(looks::layers));
        QVERIFY(kept(looks::gradient));
        QVERIFY(kept(looks::buttons));
        QVERIFY(kept(looks::progress));
        {
            const Steps steps({ [](QDialog* d) {
                const auto* sample = d->findChild<QLabel*>("sample");
                QVERIFY(!sample->pixmap().isNull());
                d->findChild<QTableWidget*>()->selectRow(1);
                button(d, "Move down")->click();
                save(d);
            } });
            const QJsonArray order = b.studio.get("look")["layers"].toArray();
            looks::layers(w, b.studio);
            QCOMPARE(b.studio.get("look")["layers"].toArray().at(1).toObject()["id"], order.at(2).toObject()["id"]);
        }
        {
            const Steps steps({ [](QDialog* d) {
                button(d, "Add stop")->click();
                save(d);
            } });
            looks::gradient(w, b.studio);
            QCOMPARE(b.skin()["stops"].toArray().size(), 1);
            QCOMPARE(b.skin()["stops"].toArray().at(0).toObject()["position"].toInt(), 50);
        }
        {
            const Steps steps({ [](QDialog* d) {
                d->findChild<QLineEdit*>("primaryLabel")->setText("Go");
                d->findChild<QComboBox*>("primaryIcon")->setCurrentText("▶");
                save(d);
            } });
            looks::buttons(w, b.studio);
            QCOMPARE(b.skin()["primary"].toObject()["label"].toString(), QString("Go"));
            QCOMPARE(b.skin()["primary"].toObject()["icon"].toString(), QString("▶"));
        }
        {
            const Steps steps({ [](QDialog* d) { button(d, "Close")->click(); } });
            looks::demo(w, b.studio);
        }
        QVERIFY(b.studio.get("look")["background"].toBool()); // les images sont toujours là
    }

    void fontsAndGallery()
    {
        Bench b;
        b.studio.act("look/set", { { "skin", QJsonObject { { "modern", true } } } });
        auto* w = b.window.get();
        if (!b.studio.get("fonts")["families"].toArray().isEmpty()) {
            const Steps steps({ [](QDialog* d) {
                auto* list = d->findChild<QListWidget*>("families");
                auto* status = d->findChild<QLabel*>("status");
                for (int i = 0; i < std::min(30, list->count()); i++) { // la première qui convient
                    list->setCurrentRow(i);
                    QTest::qWait(90);
                    if (!d->findChild<QLabel*>("sample")->pixmap().isNull())
                        break;
                }
                QVERIFY(!status->text().isEmpty());
                save(d);
            } });
            looks::fonts(w, b.studio);
            QVERIFY(!b.skin()["fontName"].toString().isEmpty());
        }
        b.studio.act("skin/save", { { "path", b.path("one.rustineskin") } });
        {
            const Steps steps({ [&](QDialog* d) {
                auto* cards = d->findChild<QListWidget*>("cards");
                QCOMPARE(cards->count(), 9);
                QVERIFY(!cards->item(0)->icon().isNull());
                ask::scripted = { { b.path("one.rustineskin") } };
                button(d, "Import...")->click();
                QCOMPARE(cards->count(), 10);
                QCOMPARE(cards->currentRow(), 9);
                button(d, "★ Favorite")->click();
                QCOMPARE(cards->item(9)->text(), QString("★ one"));
                cards->setCurrentRow(3);
                save(d);
            } });
            looks::gallery(w, b.studio);
        }
        QCOMPARE(b.studio.setting("favorites").toArray().size(), 1);
        QCOMPARE(b.skin()["accent"], b.studio.get("look")["skin"].toObject()["accent"]);
    }

    void saveOpenCreateAndQuit()
    {
        Bench b;
        auto* list = b.script();
        list->insert("module/new", { { "index", 13 } });
        {
            const Steps steps({ [](QDialog* d) {
                d->findChild<QPlainTextEdit*>("text")->setPlainText("Bonjour");
                save(d);
            } });
            list->editAt(0);
        }
        QVERIFY(b.window->windowTitle().endsWith(" *"));
        ask::scripted = { { b.path("essai") } }; // l'extension est ajoutée
        QVERIFY(b.window->save(false));
        QVERIFY(QFile::exists(b.path("essai.rustine")));
        QCOMPARE(b.window->windowTitle(), QString("Rustine - essai.rustine"));
        list->remove(0);
        QVERIFY(b.window->save(false));
        QCOMPARE(b.studio.call("versions").toArray().size(), 1);
        {
            const Steps steps({ save });
            const QString p = dialogs::versions(b.window.get(), b.studio);
            QVERIFY(b.studio.act("versions/restore", { { "path", p } }));
        }
        QCOMPARE(list->count(), 1);
        // quitter : annuler, puis abandonner
        {
            const Steps steps({ answer(2) });
            QVERIFY(!b.window->close());
        }
        // une erreur de lecture se dit
        {
            const Steps steps({ answer(1), answer(0) });
            b.window->open(b.write("faux.rustine", "{}"));
        }
        if (b.studio.fixed()["linux"].toBool()) {
            b.studio.set("windows", false);
            b.write("sortie", "ancien");
            ask::scripted = { { b.path("sortie") } };
            b.window->create();
            QCOMPARE(b.state()["journal"].toArray().size(), 1);
            QVERIFY(QFileInfo(b.path("sortie")).size() > 1000000);
            QVERIFY(QFileInfo(b.path("sortie")).isExecutable());
        }
        {
            const Steps steps({ answer(1) });
            QVERIFY(b.window->close());
        }
        // rouvrir
        Bench other(b.path("essai.rustine"));
        QCOMPARE(other.script()->count(), 0);
    }

    void recoveryAfterACrash()
    {
        QTemporaryDir dir;
        {
            Studio s(dir.path());
            s.set("welcome", false);
            MainWindow w(s);
            s.act("module/new", { { "index", 13 } });
            QTest::qWait(900); // l'écriture attend un moment calme
        }
        Studio s(dir.path());
        MainWindow w(s);
        w.show();
        const Steps steps({ answer(0) });
        w.start({ });
        QCOMPARE(w.findChild<Script*>("script")->count(), 1);
        QVERIFY(s.get("state")["dirty"].toBool());
    }

    void welcomeAndShortcuts()
    {
        Bench b;
        {
            const Steps steps({ [](QDialog* d) {
                for (auto* t : d->findChildren<QToolButton*>())
                    if (t->text() == "Sakura")
                        return t->click();
                QFAIL("pas de modèle");
            } });
            const auto c = dialogs::welcome(b.window.get(), b.studio);
            QCOMPARE(int(c.what), int(dialogs::Choice::Template));
            QCOMPARE(c.index, 8);
        }
        b.studio.set("keys", QJsonObject { { "open", "Ctrl+Comma" }, { "edit", "Enter" }, { "quit", "" } }); // écrits par la 0.5
        QCOMPARE(shortcut(b.studio, commands[1]), QKeySequence("Ctrl+,"));
        QCOMPARE(shortcut(b.studio, commands[10]), QKeySequence(Qt::Key_Return));
        QVERIFY(shortcut(b.studio, commands[6]).isEmpty());
        b.studio.set("keys", QJsonObject());
        const Steps steps({ [](QDialog* d) {
                               d->findChild<QKeySequenceEdit*>("key-open")->setKeySequence(QKeySequence("Ctrl+N"));
                               save(d);
                           },
            answer(0), // déjà pris
            [](QDialog* d) {
                d->findChild<QKeySequenceEdit*>("key-open")->setKeySequence(QKeySequence("Ctrl+K"));
                save(d);
            } });
        QVERIFY(dialogs::shortcuts(b.window.get(), b.studio));
        QCOMPARE(shortcut(b.studio, commands[1]), QKeySequence("Ctrl+K"));
    }

    void languageAndTheme()
    {
        Bench b({ }, true);
        QCOMPARE(b.find<QPushButton>("add")->text(), QString("Ajouter"));
        QSignalSpy asked(&b.studio, &Studio::languageChanged);
        b.studio.set("french", false);
        QCOMPARE(asked.count(), 1);
        MainWindow again(b.studio);
        QCOMPARE(again.findChild<QPushButton*>("add")->text(), QString("Add"));
        again.findChild<QAction*>("light")->trigger();
        QVERIFY(theme::isLight());
        QVERIFY(b.studio.setting("light").toBool());
        again.findChild<QAction*>("light")->trigger();
    }

    void contextMenusAreTranslated()
    {
        Bench b({ }, true);
        QLineEdit e("abc");
        const std::unique_ptr<QMenu> m(e.createStandardContextMenu());
        QStringList names;
        for (const auto* a : m->actions())
            names << a->text().section('\t', 0, 0).remove('&');
        QVERIFY2(names.contains("Coller"), qPrintable(names.join('|')));
    }
};

QTEST_MAIN(StudioTests)
#include "studio.moc"
