#pragma once
#include "studio.h"
#include <QDialog>
#include <QPushButton>
#include <functional>

class QCheckBox;
class QComboBox;
class QFormLayout;
class QGroupBox;
class QLabel;
class QLineEdit;
class QPlainTextEdit;
class QSpinBox;
class QVBoxLayout;

constexpr double autoColor = 0x1000000; // au-delà des couleurs : automatique

// La molette fait défiler la page : elle ne change un réglage que s'il a le clavier.
void guardWheel(QWidget*);
QLabel* note(const char* english); // explication en gris, sur plusieurs lignes

// Une couleur et son nom. Un clic ouvre le sélecteur ; avec `automatic`, un clic droit revient à la couleur automatique.
class ColorButton : public QPushButton {
    Q_OBJECT
public:
    ColorButton(const QString& name, bool automatic = false, bool showName = true);
    void setColor(double color);
    double color() const { return value; }

signals:
    void picked(double color); // aussi pendant le choix : l'aperçu suit

protected:
    void contextMenuEvent(QContextMenuEvent*) override;

private:
    void choose();
    double value = 0;
    QString name;
    bool automatic;
};

using Choices = QList<QPair<QJsonValue, QString>>;
Choices numbered(const QStringList& names); // 0, 1, 2...

// Un dialogue dont les éléments remplissent un objet JSON, chacun par sa clé.
class Form : public QDialog {
    Q_OBJECT
public:
    Form(Studio&, QWidget* window, const QString& title, const QJsonObject& data, int width = 520, const char* save = "Save");

    QLineEdit* line(const char* key, const QString& hint = { });
    QPlainTextEdit* area(const char* key, int rows);
    QCheckBox* check(const char* key, const char* name, const char* tip = nullptr);
    QComboBox* combo(const char* key, const Choices&);
    QComboBox* suggested(const char* key, const QStringList&); // liste où l'on peut écrire autre chose
    QSpinBox* spin(const char* key, int low, int high, const QString& unit = { });
    // Nombre hexadécimal. `zero` : montre aussi zéro ; `small` : 32 bits, un vrai nombre dans le JSON.
    QLineEdit* hex(const char* key, bool zero, bool small = false);
    QWidget* pattern(const char* key, QLineEdit** edit = nullptr); // motif d'octets et sa longueur
    void radio(const char* key, const Choices&, QVBoxLayout*);
    void onSave(std::function<void(QJsonObject&)> f) { savers << std::move(f); }

    QVBoxLayout* group(const char* title, QVBoxLayout* in = nullptr);
    QFormLayout* rows(QVBoxLayout* in = nullptr);
    QPushButton* button(const char* name, std::function<void()>);

    QJsonObject value() const; // ce qui est saisi
    // Au bouton principal ; vrai pour fermer.
    std::function<bool()> accepting = [] { return true; };
    void accept() override;

    Studio& studio;
    QJsonObject data;
    QVBoxLayout* body;

private:
    QList<std::function<void(QJsonObject&)>> savers;
};

// Tableau d'éléments JSON, avec ses boutons.
class QTableWidget;
class ListEditor : public QWidget {
    Q_OBJECT
public:
    using Text = std::function<QString(const QJsonObject&, int column)>;
    using Edit = std::function<bool(QJsonObject&)>;
    ListEditor(const QJsonArray& rows, const QJsonObject& fresh, const QStringList& columns, Text, Edit);
    const QJsonArray& rows() const { return all; }
    void append(const QJsonArray&);
    int current() const;

private:
    void show(int select);
    void edit(int row);
    QJsonArray all;
    QJsonObject fresh;
    Text text;
    Edit editor;
    QTableWidget* table;
};

int row(const QTableWidget*);
