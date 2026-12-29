#pragma once
#include "bridge.h"
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>

class QTranslator;
class QWidget;

// Texte de l'interface : l'anglais sert de clé.
QString T(const char* english);

// Le moteur : tout ce qui n'est pas de l'affichage passe par lui.
class Studio : public QObject {
    Q_OBJECT
public:
    explicit Studio(const QString& dir = { }); // vide : dossiers de l'utilisateur
    ~Studio() override;

    // Lit, sans rien annoncer. Une erreur est dans « error ».
    QJsonValue call(const char* name, const QJsonObject& arguments = { });
    QJsonObject get(const char* name, const QJsonObject& arguments = { }) { return call(name, arguments).toObject(); }
    // Agit sur le projet : garde d'abord la saisie en cours, affiche une erreur, et annonce le changement.
    bool act(const char* name, const QJsonObject& arguments = { }, QWidget* window = nullptr, QJsonObject* reply = nullptr);
    // Lit ; une erreur s'affiche et rend faux.
    bool ask(QWidget* window, const char* name, const QJsonObject& arguments, QJsonObject& reply);
    // Attend la fin du travail lancé en arrière-plan.
    bool wait(QWidget* window, QJsonObject* reply = nullptr);
    QImage image(const char* name, const QJsonObject& arguments = { });
    void commit() { emit committing(); }

    QJsonValue setting(const char* key);
    void set(const char* key, const QJsonValue& value);

    const QJsonObject& fixed() const { return constants; } // noms des modules, des effets...
    RqStudio* raw() const { return engine; }

signals:
    void committing(); // un texte en cours de saisie doit être gardé
    void changed();
    void languageChanged();

private:
    void readTexts();
    RqStudio* engine;
    QJsonObject constants;
    QTranslator* qtTexts = nullptr;
};
