#pragma once
#include <QLineEdit>
#include <QStringList>
#include <deque>

class QHBoxLayout;
class Studio;

// Messages, questions et choix de fichiers.
namespace ask {
void alert(QWidget* window, const QString& text);
bool yes(QWidget* window, const QString& text);
int choose(QWidget* window, const QString& text, const QStringList& buttons); // -1 : Échap
bool name(QWidget* window, const QString& title, QString& text);

// Chaque usage (« key ») retient son dernier dossier. Vide : abandon.
QString open(QWidget* window, Studio&, const char* key, const QString& title, const QString& kinds = { });
QStringList openSeveral(QWidget* window, Studio&, const char* key, const QString& title);
QString folder(QWidget* window, Studio&, const char* key, const QString& title);
// `extension` est ajoutée si elle manque, et un fichier existant n'est remplacé qu'avec l'accord de l'utilisateur.
QString save(QWidget* window, Studio&, const char* key, const QString& title, const QString& name, const QString& extension = { },
    const QString& kinds = { });

// Tests : réponses des sélecteurs de fichiers, dans l'ordre.
extern std::deque<QStringList> scripted;
}

// Champ de fichier : bouton « ... », ou fichier déposé dessus.
class FileField : public QWidget {
    Q_OBJECT
public:
    // `target` : le nom d'un fichier du patch, dont seul le nom est repris ; sinon un vrai chemin.
    FileField(Studio&, bool target, const QString& text = { });
    QString text() const { return edit->text().trimmed(); }
    void take(const QString& path);

    QLineEdit* edit;
    QString last; // le vrai fichier choisi

signals:
    void picked(const QString& path);

private:
    bool target;
};

// Les fichiers et dossiers déposés sur un élément.
class DropFilter : public QObject {
    Q_OBJECT
public:
    explicit DropFilter(QWidget*);

signals:
    void dropped(const QStringList& paths);

protected:
    bool eventFilter(QObject*, QEvent*) override;
};
