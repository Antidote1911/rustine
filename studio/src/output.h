#pragma once
#include <QJsonObject>
#include <QScrollArea>

class QCheckBox;
class QLabel;
class QLineEdit;
class QPushButton;
class QSlider;
class QToolButton;
class Studio;

// Musique, icône, plateformes et compression.
class OutputPanel : public QScrollArea {
    Q_OBJECT
public:
    explicit OutputPanel(Studio&);
    void show(const QJsonObject& state);

private:
    void chooseMusic();
    void followPlayer(const char* act = "", int to = 0);

    Studio& studio;
    QCheckBox* music;
    QLineEdit *song, *icon;
    QLabel *name, *time, *picture;
    QToolButton *play, *stop;
    QSlider* position;
    bool playing = false;
};
