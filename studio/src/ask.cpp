#include "ask.h"
#include "studio.h"
#include <QDropEvent>
#include <QFileDialog>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QInputDialog>
#include <QMessageBox>
#include <QMimeData>
#include <QPushButton>
#include <QToolButton>
#include <QUrl>

namespace ask {
std::deque<QStringList> scripted;

static bool answered(QStringList& paths)
{
    if (scripted.empty())
        return false;
    paths = scripted.front();
    scripted.pop_front();
    return true;
}

void alert(QWidget* window, const QString& text) { choose(window, text, { "OK" }); }

bool yes(QWidget* window, const QString& text) { return choose(window, text, { T("Yes"), T("No") }) == 0; }

int choose(QWidget* window, const QString& text, const QStringList& buttons)
{
    QMessageBox d(buttons.size() == 1 ? QMessageBox::Information : QMessageBox::Question, "Rustine", { }, QMessageBox::NoButton, window);
    d.setTextFormat(Qt::PlainText);
    d.setText(text);
    QList<QAbstractButton*> all;
    for (const QString& b : buttons)
        all << d.addButton(b, QMessageBox::ActionRole);
    d.setDefaultButton(qobject_cast<QPushButton*>(all.first()));
    // Échap et la croix valent le dernier bouton : le refus.
    d.setEscapeButton(all.last());
    d.exec();
    return int(all.indexOf(d.clickedButton()));
}

bool name(QWidget* window, const QString& title, QString& text)
{
    bool ok = false;
    const QString t = QInputDialog::getText(window, title, T("Name"), QLineEdit::Normal, text, &ok).trimmed();
    if (ok)
        text = t;
    return ok;
}

static QString start(Studio& s, const char* key, const QString& name = { })
{
    const QString dir = s.get("dir", { { "key", key } })["path"].toString();
    return dir.isEmpty() ? name : name.isEmpty() ? dir : QDir(dir).filePath(name);
}
static QStringList kept(Studio& s, const char* key, const QStringList& found)
{
    if (!found.isEmpty() && !found.first().isEmpty())
        s.call("settings/dir", { { "key", key }, { "path", found.first() } });
    return found;
}

QString open(QWidget* window, Studio& s, const char* key, const QString& title, const QString& kinds)
{
    QStringList found;
    if (!answered(found))
        found << QFileDialog::getOpenFileName(window, title, start(s, key), kinds);
    return kept(s, key, found).value(0);
}

QStringList openSeveral(QWidget* window, Studio& s, const char* key, const QString& title)
{
    QStringList found;
    if (!answered(found))
        found = QFileDialog::getOpenFileNames(window, title, start(s, key));
    return kept(s, key, found);
}

QString folder(QWidget* window, Studio& s, const char* key, const QString& title)
{
    QStringList found;
    if (!answered(found))
        found << QFileDialog::getExistingDirectory(window, title, start(s, key));
    return kept(s, key, found).value(0);
}

QString save(
    QWidget* window, Studio& s, const char* key, const QString& title, const QString& name, const QString& extension, const QString& kinds)
{
    QStringList found;
    if (!answered(found))
        found << QFileDialog::getSaveFileName(window, title, start(s, key, name), kinds);
    QString p = kept(s, key, found).value(0);
    if (p.isEmpty() || extension.isEmpty() || p.endsWith(extension, Qt::CaseInsensitive))
        return p;
    p += extension; // le sélecteur n'a demandé que pour le nom sans extension
    if (QFileInfo::exists(p) && !yes(window, T("Replace %1?").arg(QFileInfo(p).fileName())))
        return { };
    return p;
}
}

FileField::FileField(Studio& s, bool target, const QString& text)
    : edit(new QLineEdit(text))
    , target(target)
{
    auto* row = new QHBoxLayout(this);
    row->setContentsMargins({ });
    row->addWidget(edit, 1);
    auto* browse = new QToolButton;
    browse->setText("...");
    row->addWidget(browse);
    setFocusProxy(edit);
    edit->setPlaceholderText(T("drag and drop your file here"));
    if (target)
        edit->setToolTip(T(
            "Examples for target filenames:\n  targetfile.exe\n  subfolder/targetfile.exe\n  %windir%\\system32\\targetfile.exe\n  %HOME%/.config/app.conf   (Linux)\n  *.exe or *   (the user selects the file)\n  %rustine_last_path%/myfile.exe\n  %rustine_last_file%"));
    connect(browse, &QToolButton::clicked, this, [this, &s] {
        const QString p = ask::open(window(), s, "files", T("Open"));
        if (!p.isEmpty())
            take(p);
    });
    connect(new DropFilter(edit), &DropFilter::dropped, this, [this](const QStringList& all) { take(all.first()); });
}

void FileField::take(const QString& path)
{
    last = path;
    edit->setText(target ? QFileInfo(path).fileName() : QDir::toNativeSeparators(path));
    emit picked(path);
}

DropFilter::DropFilter(QWidget* w)
    : QObject(w)
{
    w->setAcceptDrops(true);
    w->installEventFilter(this);
}

bool DropFilter::eventFilter(QObject*, QEvent* e)
{
    // Un QLineEdit décide aussi pendant le déplacement.
    if (e->type() != QEvent::DragEnter && e->type() != QEvent::DragMove && e->type() != QEvent::Drop)
        return false;
    auto* d = static_cast<QDropEvent*>(e);
    QStringList paths;
    for (const QUrl& u : d->mimeData()->urls())
        if (u.isLocalFile())
            paths << u.toLocalFile();
    if (paths.isEmpty())
        return false;
    d->acceptProposedAction();
    if (e->type() == QEvent::Drop)
        emit dropped(paths);
    return true;
}
