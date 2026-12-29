#include "output.h"
#include "ask.h"
#include "fields.h"
#include "studio.h"
#include "theme.h"
#include <QCheckBox>
#include <QDir>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QIconEngine>
#include <QLabel>
#include <QLineEdit>
#include <QPainter>
#include <QSlider>
#include <QTimer>
#include <QToolButton>

static QLineEdit* readOnly(const QString& hint)
{
    auto* e = new QLineEdit;
    e->setReadOnly(true);
    e->setPlaceholderText(hint);
    return e;
}
static QToolButton* tool(const QString& text, const QString& tip = { })
{
    auto* b = new QToolButton;
    b->setText(text);
    b->setToolTip(tip);
    return b;
}

enum class Media { Back, Play, Pause, Stop, Next };
// Dessinées à chaque affichage : elles suivent le thème, que celles du système ignorent.
class MediaIcon : public QIconEngine {
public:
    explicit MediaIcon(Media m)
        : media(m)
    {
    }
    void paint(QPainter* p, const QRect& area, QIcon::Mode mode, QIcon::State) override
    {
        p->save();
        p->setRenderHint(QPainter::Antialiasing);
        p->setPen(Qt::NoPen);
        p->setBrush(mode == QIcon::Disabled ? theme::colors().weak : theme::colors().text);
        p->translate(area.topLeft());
        p->scale(area.width() / 16.0, area.height() / 16.0);
        const auto triangle = [p](double from, double to) { p->drawPolygon(QPolygonF { { from, 3 }, { to, 8 }, { from, 13 } }); };
        switch (media) {
        case Media::Play:
            triangle(4, 13);
            break;
        case Media::Pause:
            p->drawRect(QRectF(4, 3, 3, 10));
            p->drawRect(QRectF(9, 3, 3, 10));
            break;
        case Media::Stop:
            p->drawRect(QRectF(4, 4, 8, 8));
            break;
        case Media::Next:
            triangle(3, 11);
            p->drawRect(QRectF(11, 3, 2, 10));
            break;
        case Media::Back:
            triangle(13, 5);
            p->drawRect(QRectF(3, 3, 2, 10));
            break;
        }
        p->restore();
    }
    QPixmap pixmap(const QSize& size, QIcon::Mode mode, QIcon::State state) override
    {
        QPixmap out(size);
        out.fill(Qt::transparent);
        QPainter p(&out);
        paint(&p, QRect({ }, size), mode, state);
        return out;
    }
    QIconEngine* clone() const override { return new MediaIcon(media); }

private:
    Media media;
};
static QIcon mediaIcon(Media m) { return QIcon(new MediaIcon(m)); }

OutputPanel::OutputPanel(Studio& s)
    : studio(s)
{
    auto* page = new QWidget;
    auto* all = new QVBoxLayout(page);
    all->setSpacing(8);
    const auto group = [&](const char* title) {
        auto* g = new QGroupBox(T(title));
        all->addWidget(g);
        return new QVBoxLayout(g);
    };

    auto* tune = group("Music");
    auto* line = new QHBoxLayout;
    tune->addLayout(line);
    music = new QCheckBox;
    music->setAccessibleName(T("Music"));
    song = readOnly("*.xm  *.mod  *.s3m");
    auto* choose = tool("...", T("select a module"));
    line->addWidget(music);
    line->addWidget(song, 1);
    line->addWidget(choose);
    connect(choose, &QToolButton::clicked, this, &OutputPanel::chooseMusic);
    connect(music, &QCheckBox::clicked, this, [this](bool on) {
        if (!on)
            studio.act("music");
        else if (song->text().isEmpty())
            chooseMusic();
        else
            studio.act("music", { { "path", song->text() } }, window());
        show(studio.get("state")); // la case suit ce qui a vraiment changé
    });
    auto* title = new QHBoxLayout;
    tune->addLayout(title);
    name = new QLabel;
    name->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    time = new QLabel;
    title->addWidget(name, 1);
    title->addWidget(time);
    auto* controls = new QHBoxLayout;
    tune->addLayout(controls);
    const auto media = [&](Media icon, const char* tip) {
        auto* b = new QToolButton;
        b->setIcon(mediaIcon(icon));
        b->setToolTip(T(tip));
        b->setAutoRaise(true);
        controls->addWidget(b);
        return b;
    };
    auto* back = media(Media::Back, "previous module in the same folder");
    play = media(Media::Play, "Play");
    stop = media(Media::Stop, "Stop");
    auto* next = media(Media::Next, "next module in the same folder");
    for (const auto& [b, by] : { std::pair(back, -1), std::pair(next, 1) })
        connect(b, &QToolButton::clicked, this, [this, by] { studio.act("music/step", { { "by", by } }, window()); });
    connect(play, &QToolButton::clicked, this, [this] { followPlayer(playing ? "pause" : "play"); });
    connect(stop, &QToolButton::clicked, this, [this] { followPlayer("stop"); });
    position = new QSlider(Qt::Horizontal);
    position->setAccessibleName(T("Position"));
    controls->addWidget(position, 2);
    connect(position, &QSlider::sliderMoved, this, [this](int to) { followPlayer("seek", to); });
    auto* volume = new QSlider(Qt::Horizontal);
    volume->setRange(0, 100);
    volume->setValue(studio.setting("volume").toInt());
    volume->setToolTip(T("Volume (in this program only)"));
    volume->setAccessibleName(T("Volume (in this program only)"));
    guardWheel(volume);
    guardWheel(position);
    controls->addWidget(volume, 1);
    connect(volume, &QSlider::valueChanged, this, [this](int v) {
        studio.set("volume", v);
        followPlayer();
    });

    auto* looks = new QHBoxLayout;
    group("Icon")->addLayout(looks);
    picture = new QLabel;
    icon = readOnly(T("default icon"));
    icon->setToolTip(T("Windows: icon of the file and of the window. Linux: icon of the window only."));
    auto *browse = tool("..."), *none = tool("✖", T("default icon"));
    looks->addWidget(picture);
    looks->addWidget(icon, 1);
    looks->addWidget(browse);
    looks->addWidget(none);
    connect(browse, &QToolButton::clicked, this, [this] {
        const QString p = ask::open(
            window(), studio, "icons", T("Open"), T("Images (*.ico *.png *.svg *.bmp *.jpg *.jpeg *.gif *.webp);;All files (*)"));
        if (!p.isEmpty())
            studio.act("icon", { { "path", p } }, window());
    });
    connect(none, &QToolButton::clicked, this, [this] { studio.act("icon"); });

    auto* targets = group("create patch for");
    const auto option = [&](const char* key, const QString& text, const QString& tip) {
        auto* c = new QCheckBox(text);
        c->setObjectName(key);
        c->setToolTip(tip);
        c->setChecked(studio.setting(key).toBool());
        connect(c, &QCheckBox::toggled, this, [this, key](bool on) {
            studio.set(key, on);
            emit studio.changed(); // les vérifications dépendent de la plateforme
        });
        targets->addWidget(c);
        return c;
    };
    for (const auto& [key, text] : { std::pair("linux", "Linux x86-64"), std::pair("windows", "Windows x64 (*.exe)") }) {
        auto* c = option(key, text, { });
        if (!studio.fixed()[key].toBool()) {
            c->setChecked(false);
            c->setEnabled(false);
            c->setToolTip(T("The template of this platform was not built."));
        }
    }
    option("protect", T("Protect patch (Ed25519)"),
        "<span>"
            + T("Sign the patcher, mask and chain-encrypt its script, and quietly neutralize it under a debugger. The SHA-256 checksum is shown in Checks.")
            + "</span>"); // en HTML, l'infobulle passe à la ligne
    option("run_after", T("run patcher after creation"), T("The Linux patcher, or the Windows one with Wine."));

    auto* packer = new QHBoxLayout;
    group("Compress")->addLayout(packer);
    auto* pack = new QCheckBox;
    pack->setAccessibleName(T("Compress"));
    pack->setChecked(studio.setting("pack").toBool());
    auto* command = new QLineEdit(studio.setting("packer").toString());
    command->setToolTip(T("Command of an external packer; %s is the patcher.") + '\n'
        + T("Smaller patchers, but antivirus programs often distrust packed files."));
    connect(pack, &QCheckBox::toggled, this, [this](bool on) { studio.set("pack", on); });
    connect(command, &QLineEdit::textChanged, this, [this](const QString& t) { studio.set("packer", t); });
    packer->addWidget(pack);
    packer->addWidget(command, 1);
    all->addStretch();

    setWidget(page);
    setWidgetResizable(true);
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    setMinimumWidth(290);
    auto* tick = new QTimer(this);
    connect(tick, &QTimer::timeout, this, [this] {
        if (isVisible() || playing)
            followPlayer();
    });
    tick->start(200);
}

void OutputPanel::show(const QJsonObject& state)
{
    music->setChecked(state["music"].toBool());
    song->setText(state["musicPath"].toString());
    song->setCursorPosition(int(song->text().size()));
    icon->setText(state["iconPath"].toString());
    icon->setCursorPosition(int(icon->text().size()));
    picture->setVisible(state["icon"].toBool());
    if (state["icon"].toBool()) {
        QImage image = studio.image("icon", { { "w", int(24 * devicePixelRatioF()) } });
        image = image.scaled(QSize(24, 24) * devicePixelRatioF(), Qt::KeepAspectRatio, Qt::SmoothTransformation);
        image.setDevicePixelRatio(devicePixelRatioF());
        picture->setPixmap(QPixmap::fromImage(image));
    }
    followPlayer();
}

void OutputPanel::followPlayer(const char* act, int to)
{
    const QJsonObject p = studio.get("player", { { "act", act }, { "to", to } });
    const bool has = p["music"].toBool();
    if (p["playing"].toBool() != playing || !*act) {
        playing = p["playing"].toBool();
        play->setIcon(mediaIcon(playing ? Media::Pause : Media::Play));
        play->setToolTip(playing ? T("Pause") : T("Play"));
    }
    play->setEnabled(has);
    stop->setEnabled(has);
    name->setText(p["name"].toString());
    time->setText(p["time"].toString());
    position->setEnabled(p["total"].toInt() > 0);
    if (!position->isSliderDown()) {
        position->setRange(0, std::max(1, p["total"].toInt()));
        position->setValue(p["at"].toInt());
    }
}

void OutputPanel::chooseMusic()
{
    const QString p
        = ask::open(window(), studio, "music", T("Open"), T("Tracker modules (*.xm *.mod *.s3m *.XM *.MOD *.S3M);;All files (*)"));
    if (!p.isEmpty())
        studio.act("music", { { "path", p } }, window());
}
