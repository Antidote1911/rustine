#pragma once
#include <QJsonObject>
#include <QScrollArea>
#include <functional>

class ColorButton;
class QElapsedTimer;
class QCheckBox;
class QFormLayout;
class QGroupBox;
class QLabel;
class QPushButton;
class QToolButton;
class Studio;

// Le panneau de l'apparence du patch.
class LookPanel : public QScrollArea {
    Q_OBJECT
public:
    explicit LookPanel(Studio&);
    void refresh(); // relit l'apparence

protected:
    void timerEvent(QTimerEvent*) override;

private:
    QGroupBox* selection();
    void presets(QGroupBox*);
    void settings(QGroupBox*);
    void spin(QFormLayout*, const char* name, const char* key, int low, int high, const QString& unit, bool modern = false);
    QWidget* slider(QFormLayout*, const char* name, const char* key);
    void choice(QFormLayout*, const char* name, const char* key, const QList<QPair<QJsonValue, QString>>&);
    void send(const char* key, const QJsonValue&);
    void openSkin(const QString& path);
    void saveSkin();
    void exportPresets();

    Studio& studio;
    QJsonObject state, skin;
    bool loading = false;
    QList<std::function<void()>> loaders;
    QList<QWidget*> modernOnly;
    QList<QToolButton*> thumbs;
    int turn = 0;
    QElapsedTimer* clock;
};
