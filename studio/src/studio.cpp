#include "studio.h"
#include "ask.h"
#include <QApplication>
#include <QDialog>
#include <QHash>
#include <QJsonDocument>
#include <QLibraryInfo>
#include <QProgressBar>
#include <QTimer>
#include <QTranslator>
#include <QVBoxLayout>

static QHash<QString, QString> texts;

QString T(const char* english)
{
    const QString key = QString::fromUtf8(english);
    return texts.value(key, key);
}

Studio::Studio(const QString& dir)
{
    const QByteArray d = dir.toUtf8();
    engine = rq_new(d.constData(), size_t(d.size()));
    readTexts();
}

Studio::~Studio() { rq_free(engine); }

QJsonValue Studio::call(const char* name, const QJsonObject& arguments)
{
    const QByteArray in = QJsonDocument(arguments).toJson(QJsonDocument::Compact);
    const QByteArray out = rq_call(engine, name, strlen(name), in.constData(), size_t(in.size()));
    if (out.startsWith('{'))
        return QJsonDocument::fromJson(out).object();
    if (out.startsWith('['))
        return QJsonDocument::fromJson(out).array();
    return { };
}

bool Studio::ask(QWidget* window, const char* name, const QJsonObject& arguments, QJsonObject& reply)
{
    reply = get(name, arguments);
    const QString error = reply["error"].toString();
    if (!error.isEmpty())
        ask::alert(window, error);
    return error.isEmpty();
}

bool Studio::act(const char* name, const QJsonObject& arguments, QWidget* window, QJsonObject* reply)
{
    emit committing();
    const QJsonObject done = get(name, arguments);
    if (reply)
        *reply = done;
    const QString error = done["error"].toString();
    emit changed(); // même après un échec : une partie du travail a pu se faire
    if (!error.isEmpty())
        ask::alert(window ? window : QApplication::activeWindow(), error);
    return error.isEmpty();
}

bool Studio::wait(QWidget* window, QJsonObject* reply)
{
    QDialog d(window, Qt::Dialog | Qt::CustomizeWindowHint | Qt::WindowTitleHint);
    d.setWindowTitle("Rustine");
    auto* bar = new QProgressBar;
    bar->setRange(0, 0);
    bar->setTextVisible(false);
    bar->setMinimumWidth(240);
    (new QVBoxLayout(&d))->addWidget(bar);
    QJsonValue done;
    bool over = false;
    QTimer timer;
    connect(&timer, &QTimer::timeout, &d, [&] {
        done = call("job");
        over = done.isObject();
        if (over)
            d.accept();
    });
    timer.start(30);
    while (!over) // Échap ne l'interrompt pas
        d.exec();
    emit changed();
    const QString error = done["error"].toString();
    if (!error.isEmpty())
        ask::alert(window, error);
    if (reply)
        *reply = done.toObject();
    return error.isEmpty();
}

QImage Studio::image(const char* name, const QJsonObject& arguments)
{
    const QByteArray in = QJsonDocument(arguments).toJson(QJsonDocument::Compact);
    int32_t w = 0, h = 0;
    const uint32_t* px = rq_image(engine, name, strlen(name), in.constData(), size_t(in.size()), &w, &h);
    if (!px)
        return { };
    // La mémoire est réutilisée par l'appel suivant.
    return QImage(reinterpret_cast<const uchar*>(px), w, h, w * 4, QImage::Format_ARGB32).copy();
}

QJsonValue Studio::setting(const char* key) { return get("settings")[QLatin1String(key)]; }

void Studio::set(const char* key, const QJsonValue& value)
{
    if (setting(key) == value)
        return;
    call("settings/set", { { key, value } });
    if (!strcmp(key, "french")) {
        readTexts();
        emit languageChanged();
    }
}

void Studio::readTexts()
{
    texts.clear();
    const QJsonObject all = get("texts");
    for (auto i = all.begin(); i != all.end(); ++i)
        texts.insert(i.key(), i.value().toString());
    constants = get("fixed");
    // Menus du clic droit, boutons et dialogues de Qt lui-même.
    if (qtTexts)
        QCoreApplication::removeTranslator(qtTexts);
    delete qtTexts;
    qtTexts = new QTranslator(this);
    if (!all.isEmpty() && qtTexts->load("qtbase_fr", QLibraryInfo::path(QLibraryInfo::TranslationsPath)))
        QCoreApplication::installTranslator(qtTexts);
}
