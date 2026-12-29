#pragma once
class QWidget;
class Studio;

// Les dialogues de l'apparence. Chacun ne change le projet qu'à son bouton principal.
namespace looks {
void layers(QWidget*, Studio&);
void gradient(QWidget*, Studio&);
void buttons(QWidget*, Studio&);
void progress(QWidget*, Studio&);
void fonts(QWidget*, Studio&);
void gallery(QWidget*, Studio&);
void demo(QWidget*, Studio&); // la fenêtre telle qu'elle répondra
}
