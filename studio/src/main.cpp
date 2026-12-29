// Le studio de Rustine. La fenêtre est en Qt ; tout le reste (projets, fabrication, dessin) est en Rust.
#include "mainwindow.h"
#include "studio.h"
#include "theme.h"
#include <QApplication>
#include <memory>

int main(int argc, char** argv)
{
    if (const int code = rq_start(); code >= 0)
        return code; // fabrication sans fenêtre, aide, version
    QApplication app(argc, argv);
    QCoreApplication::setApplicationName("rustine");
    QGuiApplication::setDesktopFileName("rustine");
    Studio studio;
    theme::apply(studio.setting("light").toBool());
    auto window = std::make_unique<MainWindow>(studio);
    // Changer de langue refait la fenêtre ; le projet, dans le moteur, ne bouge pas.
    QObject::connect(
        &studio, &Studio::languageChanged, &app,
        [&] {
            const QByteArray place = window->saveGeometry(), docks = window->saveState();
            auto next = std::make_unique<MainWindow>(studio);
            next->restoreGeometry(place);
            next->restoreState(docks);
            next->show();
            window = std::move(next);
        },
        Qt::QueuedConnection);
    window->show();
    const QString project = app.arguments().value(1);
    QMetaObject::invokeMethod(&app, [&] { window->start(project); }, Qt::QueuedConnection);
    return QApplication::exec();
}
