#pragma once

#include "effect/offscreeneffect.h"

#include <QHash>
#include <QPointF>
#include <QString>

#include <chrono>
#include <memory>
#include <optional>

namespace KWin
{

class GLShader;
class GLTexture;

/**
 * org.elementalspells.KWinSummon1 at /Effects/ElementalSummon on org.kde.KWin
 * (PRODUCTION_BIBLE section 5.2).
 *
 * originX / originY are physical pixels measured from the top-left corner of
 * the hero output, the same frame spell-daemon uses everywhere.
 */
class ElementalSummonEffect : public OffscreenEffect
{
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.elementalspells.KWinSummon1")

public:
    ElementalSummonEffect();
    ~ElementalSummonEffect() override;

    static bool supported();

    void prePaintScreen(ScreenPrePaintData &data) override;
    void prePaintWindow(RenderView *view, EffectWindow *w, WindowPrePaintData &data) override;
    void drawWindow(const RenderTarget &renderTarget, const RenderViewport &viewport, EffectWindow *w, int mask, const Region &deviceRegion, WindowPaintData &data) override;
    void postPaintScreen() override;
    bool isActive() const override;
    int requestedEffectChainPosition() const override;

public Q_SLOTS:
    Q_SCRIPTABLE bool SummonWindow(const QString &windowUuid, const QString &effectType, double originX, double originY, double durationSec, uint seed);
    Q_SCRIPTABLE bool ArmNextWindowSummon(const QString &resourceClass, const QString &effectType, double originX, double originY, double durationSec, double ttlSec, uint seed);
    Q_SCRIPTABLE void CancelSummon(const QString &windowUuid);
    Q_SCRIPTABLE uint GetVersion() const;

Q_SIGNALS:
    Q_SCRIPTABLE void SummonStarted(const QString &windowUuid, const QString &effectType, double originX, double originY);
    Q_SCRIPTABLE void SummonCompleted(const QString &windowUuid, const QString &effectType);

protected:
    void apply(EffectWindow *w, int mask, WindowPaintData &data, WindowQuadList &quads) override;

private:
    using Clock = std::chrono::steady_clock;

    struct Armed
    {
        QString resourceClass;
        QString effectType;
        QPointF origin;
        double duration;
        uint seed;
        Clock::time_point deadline;
    };

    struct Summon
    {
        QString effectType;
        /** As given by the caller: hero-output physical pixels. */
        QPointF origin;
        /** Rift core in window frame coordinates, logical pixels. */
        QPointF core;
        double duration;
        uint seed;
        Clock::time_point start;
        bool announced = false;
    };

    void slotWindowAdded(EffectWindow *w);
    void slotWindowGone(EffectWindow *w);
    bool begin(EffectWindow *w, const QString &effectType, const QPointF &origin, double duration, uint seed, bool place);
    void finish(EffectWindow *w);
    double progress(const Summon &summon) const;
    LogicalOutput *heroOutput() const;
    QPointF toGlobal(const QPointF &heroPx) const;
    bool ensureShader();
    void loadBurnMask();

    std::optional<Armed> m_armed;
    QHash<EffectWindow *, Summon> m_summons;
    std::unique_ptr<GLShader> m_shader;
    std::unique_ptr<GLTexture> m_burnMask;
    bool m_shaderFailed = false;
    bool m_maskTried = false;
    double m_whiteNits = 203.0;
};

} // namespace KWin
