#pragma once
#include <QColor>

// Les couleurs du studio Rustine, en sombre et en clair.
namespace theme {
struct Colors {
    QColor window, base, faint, raised, line, text, weak, accent, onAccent, selected;
};
const Colors& colors();
bool isLight();
QColor bad();
QColor warning();
QColor good();
void apply(bool light);
}
