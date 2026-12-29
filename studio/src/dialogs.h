#pragma once
#include <QKeySequence>
#include <QStringList>
class QWidget;
class Studio;

// Les actions du studio et leurs raccourcis.
struct Command {
    const char *id, *name, *keys;
    bool list; // seulement quand la liste des modules a le clavier
};
extern const QList<Command> commands;
QKeySequence shortcut(Studio&, const Command&);

namespace dialogs {
struct Choice {
    enum { Nothing, Recent, Template, Open } what = Nothing;
    QString path;
    int index = 0;
};
Choice welcome(QWidget*, Studio&);
void preferences(QWidget*, Studio&);
bool shortcuts(QWidget*, Studio&);
void about(QWidget*, Studio&);
QString versions(QWidget*, Studio&); // la version choisie, ou rien
}
