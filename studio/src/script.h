#pragma once
#include <QJsonArray>
#include <QListWidget>

class QMenu;
class Studio;

// Les modules du patch, dans l'ordre d'exécution, avec les sauts des événements.
class Script : public QListWidget {
    Q_OBJECT
public:
    explicit Script(Studio&);
    void show(const QJsonObject& state);
    void fillAddMenu(QMenu*);
    void insert(const char* command, QJsonObject arguments);
    void editAt(int row);
    void remove(int row);
    void move(int from, int to);

    QJsonArray jumps;
    int lanes = 0;

signals:
    void menuAsked(QPoint);

protected:
    void contextMenuEvent(QContextMenuEvent*) override;
    void startDrag(Qt::DropActions) override;
    void dropEvent(QDropEvent*) override;

private:
    Studio& studio;
};
