#pragma once
#include <QJsonObject>
class QWidget;
class Studio;

// Petits outils ouverts depuis les formulaires.
namespace tools {
QString textToHex(QWidget*, Studio&); // motif, aussi copié dans le presse-papiers ; vide : abandon
void occurrences(QWidget*, Studio&, const QString& pattern, const QString& file);
bool comparePatterns(QWidget*, Studio&, QJsonObject& result);
bool compareLoader(QWidget*, Studio&, QJsonObject& result);
bool importHex(QWidget*, Studio&); // ajoute des lignes au patch par offset ouvert
}
