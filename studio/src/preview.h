#pragma once
#include <QElapsedTimer>
#include <QImage>
#include <QJsonObject>
#include <QWidget>

class Studio;

// La vraie fenêtre du patch, dessinée par Rust. On y écrit les textes, on y déplace et on y étire les blocs.
class Preview : public QWidget {
    Q_OBJECT
public:
    explicit Preview(Studio&);
    void setZoom(double zoom);
    double zoom() const { return scale; }
    void commit(); // garde le texte en cours de saisie
    void refresh(); // l'apparence a changé
    QSize sizeHint() const override;

signals:
    void selectionChanged();

protected:
    void paintEvent(QPaintEvent*) override;
    void mousePressEvent(QMouseEvent*) override;
    void mouseMoveEvent(QMouseEvent*) override;
    void mouseReleaseEvent(QMouseEvent*) override;
    void leaveEvent(QEvent*) override;
    void keyPressEvent(QKeyEvent*) override;
    void timerEvent(QTimerEvent*) override;
    bool eventFilter(QObject*, QEvent*) override;

private:
    void draw();
    void decorate();
    void after(const QJsonObject&);
    void open(int field);
    void closeEditor();
    QPoint logical(QPointF) const;
    QRect scaled(const QJsonValue& area) const;

    Studio& studio;
    QElapsedTimer clock;
    QImage image;
    QJsonObject decor;
    double scale = 1;
    QPoint mouse { -1, -1 };
    QWidget* editor = nullptr; // QLineEdit ou QPlainTextEdit
    QJsonObject editing;
};
