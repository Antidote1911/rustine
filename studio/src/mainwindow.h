#pragma once
#include <QHash>
#include <QMainWindow>
#include <QTimer>

class LookPanel;
class OutputPanel;
class Preview;
class QListWidget;
class QMenu;
class Script;
class Studio;

class MainWindow : public QMainWindow {
    Q_OBJECT
public:
    explicit MainWindow(Studio&);
    ~MainWindow() override;
    void start(const QString& project); // récupération, projet donné ou accueil
    void open(const QString& path);
    bool save(bool asNew);
    void create();
    void run(const QString& command);

protected:
    void closeEvent(QCloseEvent*) override;
    bool eventFilter(QObject*, QEvent*) override;

private:
    QDockWidget* dock(const char* title, const char* name, QWidget*, Qt::DockWidgetArea);
    QWidget* center();
    QWidget* scriptPanel();
    void makeActions();
    void menus();
    void moduleMenu(QMenu*);
    void applyKeys();
    void refresh();
    void showChecks(const QJsonObject& state);
    bool saveIfNeeded();
    void chooseProject();
    void fromTemplate(int index);
    void welcome();
    void simulate();
    void keepLayout();

    Studio& studio;
    Script* script = nullptr;
    Preview* preview = nullptr;
    LookPanel* look = nullptr;
    OutputPanel* output = nullptr;
    QListWidget* checks = nullptr;
    QHash<QString, QAction*> actions;
    QTimer recovery;
    QByteArray layout; // disposition d'origine
};
