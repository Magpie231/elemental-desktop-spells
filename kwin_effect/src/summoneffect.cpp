#include "summoneffect.h"
#include "ktx2.h"

#include "core/output.h"
#include "core/rendertarget.h"
#include "effect/effecthandler.h"
#include "effect/effectwindow.h"
#include "opengl/glshader.h"
#include "opengl/glshadermanager.h"
#include "opengl/gltexture.h"
#include "window.h"

#include <QDBusConnection>
#include <QFile>
#include <QLoggingCategory>
#include <QStandardPaths>
#include <QUuid>
#include <QVector2D>
#include <QVector4D>

#include <epoxy/gl.h>

#include <cmath>

Q_LOGGING_CATEGORY(ELEMENTAL_SUMMON, "kwin_effect_elemental_summon", QtWarningMsg)

namespace KWin
{

static const QString s_objectPath = QStringLiteral("/Effects/ElementalSummon");
static const QString s_riftEffect = QStringLiteral("arcane_rift_v1");
static const uint s_protocolVersion = 1;
static const int s_gridX = 48;
static const int s_gridY = 32;
static const int s_maskTextureUnit = 1;

static double smooth(double x)
{
    x = std::clamp(x, 0.0, 1.0);
    return x * x * (3.0 - 2.0 * x);
}

ElementalSummonEffect::ElementalSummonEffect()
{
    connect(effects, &EffectsHandler::windowAdded, this, &ElementalSummonEffect::slotWindowAdded);
    connect(effects, &EffectsHandler::windowClosed, this, &ElementalSummonEffect::slotWindowGone);
    connect(effects, &EffectsHandler::windowDeleted, this, &ElementalSummonEffect::slotWindowGone);

    if (!QDBusConnection::sessionBus().registerObject(s_objectPath, this, QDBusConnection::ExportScriptableSlots | QDBusConnection::ExportScriptableSignals)) {
        qCWarning(ELEMENTAL_SUMMON) << "could not register" << s_objectPath << "on the session bus";
    }
}

ElementalSummonEffect::~ElementalSummonEffect()
{
    QDBusConnection::sessionBus().unregisterObject(s_objectPath);
    // The GL objects need KWin's context to be current when they go.
    if (m_shader || m_burnMask) {
        effects->makeOpenGLContextCurrent();
        m_shader.reset();
        m_burnMask.reset();
    }
}

bool ElementalSummonEffect::supported()
{
    return OffscreenEffect::supported() && effects->animationsSupported();
}

int ElementalSummonEffect::requestedEffectChainPosition() const
{
    // Same slot as the other window open/close animations.
    return 50;
}

uint ElementalSummonEffect::GetVersion() const
{
    return s_protocolVersion;
}

LogicalOutput *ElementalSummonEffect::heroOutput() const
{
    const QString wanted = qEnvironmentVariable("ELEMENTAL_SPELLS_HERO", QStringLiteral("DP-1"));
    if (LogicalOutput *named = effects->findScreen(wanted)) {
        return named;
    }
    // Same fallback as spell-daemon: the output with the most pixels.
    LogicalOutput *best = nullptr;
    double bestArea = 0;
    const auto screens = effects->screens();
    for (LogicalOutput *screen : screens) {
        const Rect g = screen->geometry();
        const double area = double(g.width()) * g.height() * screen->scale() * screen->scale();
        if (area > bestArea) {
            bestArea = area;
            best = screen;
        }
    }
    return best;
}

QPointF ElementalSummonEffect::toGlobal(const QPointF &heroPx) const
{
    const LogicalOutput *hero = heroOutput();
    if (!hero) {
        return heroPx;
    }
    return QPointF(hero->geometry().topLeft()) + heroPx / hero->scale();
}

bool ElementalSummonEffect::ArmNextWindowSummon(const QString &resourceClass, const QString &effectType, double originX, double originY, double durationSec, double ttlSec, uint seed)
{
    if (effectType != s_riftEffect || resourceClass.isEmpty() || !std::isfinite(originX) || !std::isfinite(originY)) {
        return false;
    }
    if (!(durationSec > 0.0 && durationSec <= 10.0)) {
        return false;
    }
    if (!(ttlSec > 0.0)) {
        ttlSec = 3.0;
    }
    ttlSec = std::min(ttlSec, 60.0);
    m_armed = Armed{
        .resourceClass = resourceClass,
        .effectType = effectType,
        .origin = QPointF(originX, originY),
        .duration = durationSec,
        .seed = seed,
        .deadline = Clock::now() + std::chrono::duration_cast<Clock::duration>(std::chrono::duration<double>(ttlSec)),
    };
    return true;
}

bool ElementalSummonEffect::SummonWindow(const QString &windowUuid, const QString &effectType, double originX, double originY, double durationSec, uint seed)
{
    if (effectType != s_riftEffect || !std::isfinite(originX) || !std::isfinite(originY) || !(durationSec > 0.0 && durationSec <= 10.0)) {
        return false;
    }
    EffectWindow *w = effects->findWindow(QUuid(windowUuid));
    if (!w || w->isDeleted()) {
        return false;
    }
    return begin(w, effectType, QPointF(originX, originY), durationSec, seed, false);
}

void ElementalSummonEffect::CancelSummon(const QString &windowUuid)
{
    if (windowUuid.isEmpty()) {
        // No window yet: this cancels a pending arm.
        m_armed.reset();
        return;
    }
    if (EffectWindow *w = effects->findWindow(QUuid(windowUuid)); w && m_summons.contains(w)) {
        finish(w);
        w->addRepaintFull();
    }
}

static bool classMatches(const EffectWindow *w, const QString &wanted)
{
    // windowClass() is "<resourceName> <resourceClass>".
    const auto parts = w->windowClass().split(QLatin1Char(' '), Qt::SkipEmptyParts);
    for (const QString &part : parts) {
        if (part.compare(wanted, Qt::CaseInsensitive) == 0) {
            return true;
        }
    }
    return false;
}

void ElementalSummonEffect::slotWindowAdded(EffectWindow *w)
{
    if (!m_armed) {
        return;
    }
    if (Clock::now() > m_armed->deadline) {
        m_armed.reset();
        return;
    }
    if (!w->isNormalWindow() || !classMatches(w, m_armed->resourceClass)) {
        return;
    }
    const Armed armed = *m_armed;
    m_armed.reset();
    begin(w, armed.effectType, armed.origin, armed.duration, armed.seed, true);
}

bool ElementalSummonEffect::begin(EffectWindow *w, const QString &effectType, const QPointF &origin, double duration, uint seed, bool place)
{
    if (!ensureShader()) {
        return false;
    }
    const QPointF global = toGlobal(origin);
    if (place) {
        // Centre the window on the rift, inside the hero output's work area,
        // before its first frame is painted.
        if (Window *window = w->window()) {
            const RectF frame = w->frameGeometry();
            const LogicalOutput *hero = heroOutput();
            QPointF topLeft(global.x() - frame.width() / 2, global.y() - frame.height() / 2);
            if (hero) {
                const RectF area = effects->clientArea(MaximizeArea, hero);
                topLeft.setX(std::clamp(topLeft.x(), area.left(), std::max(area.left(), area.right() - frame.width())));
                topLeft.setY(std::clamp(topLeft.y(), area.top(), std::max(area.top(), area.bottom() - frame.height())));
            }
            window->move(QPointF(std::round(topLeft.x()), std::round(topLeft.y())));
        }
    }
    const bool running = m_summons.contains(w);
    const RectF frame = w->frameGeometry();
    m_summons.insert(w, Summon{
                            .effectType = effectType,
                            .origin = origin,
                            .core = QPointF(global.x() - frame.x(), global.y() - frame.y()),
                            .duration = duration,
                            .seed = seed,
                            .start = Clock::now(),
                        });
    if (!running) {
        redirect(w);
        setShader(w, m_shader.get());
    }
    w->addRepaintFull();
    return true;
}

void ElementalSummonEffect::finish(EffectWindow *w)
{
    const auto it = m_summons.constFind(w);
    if (it == m_summons.constEnd()) {
        return;
    }
    const QString type = it->effectType;
    m_summons.erase(it);
    unredirect(w);
    Q_EMIT SummonCompleted(w->internalId().toString(QUuid::WithoutBraces), type);
}

void ElementalSummonEffect::slotWindowGone(EffectWindow *w)
{
    // OffscreenEffect unredirects a deleted window by itself; closing one
    // mid-summon hands it straight back to the close animation.
    finish(w);
}

double ElementalSummonEffect::progress(const Summon &summon) const
{
    const std::chrono::duration<double> elapsed = Clock::now() - summon.start;
    return std::clamp(elapsed.count() / summon.duration, 0.0, 1.0);
}

bool ElementalSummonEffect::isActive() const
{
    return !m_summons.isEmpty();
}

void ElementalSummonEffect::prePaintScreen(ScreenPrePaintData &data)
{
    if (!m_summons.isEmpty()) {
        data.mask |= PAINT_SCREEN_WITH_TRANSFORMED_WINDOWS;
    }
    effects->prePaintScreen(data);
}

void ElementalSummonEffect::prePaintWindow(RenderView *view, EffectWindow *w, WindowPrePaintData &data)
{
    if (auto it = m_summons.find(w); it != m_summons.end()) {
        data.setTransformed();
        data.setTranslucent();
        if (!it->announced) {
            // Frame 0: restart the clock so the first painted frame is t = 0.
            it->announced = true;
            it->start = Clock::now();
            Q_EMIT SummonStarted(w->internalId().toString(QUuid::WithoutBraces), it->effectType, it->origin.x(), it->origin.y());
        }
    }
    effects->prePaintWindow(view, w, data);
}

void ElementalSummonEffect::drawWindow(const RenderTarget &renderTarget, const RenderViewport &viewport, EffectWindow *w, int mask, const Region &deviceRegion, WindowPaintData &data)
{
    if (m_summons.contains(w)) {
        if (const auto &color = renderTarget.colorDescription()) {
            m_whiteNits = color->referenceLuminance();
        }
    }
    OffscreenEffect::drawWindow(renderTarget, viewport, w, mask, deviceRegion, data);
}

void ElementalSummonEffect::apply(EffectWindow *w, int mask, WindowPaintData &data, WindowQuadList &quads)
{
    Q_UNUSED(mask)
    Q_UNUSED(data)
    const auto it = m_summons.constFind(w);
    if (it == m_summons.constEnd()) {
        return;
    }
    const Summon &summon = *it;
    const double p = progress(summon);
    const RectF frame = w->frameGeometry();
    const RectF expanded = w->expandedGeometry();
    const double width = std::max(frame.width(), 1.0);
    const double height = std::max(frame.height(), 1.0);

    // Vertices are in window frame coordinates. Every displacement below is
    // scaled by (1 - opened), which is exactly 0 everywhere at p = 1.
    quads = quads.makeRegularGrid(s_gridX, s_gridY);
    const double seamX = width / 2;
    const double coreY = std::clamp(summon.core.y(), 0.0, height);
    const double phase = (summon.seed % 628) * 0.01;
    for (WindowQuad &quad : quads) {
        for (int i = 0; i < 4; ++i) {
            WindowVertex &v = quad[i];
            // The slit opens at the height of the rift core first.
            const double away = std::abs(v.y() - coreY) / height;
            const double opened = smooth(p * 1.7 - 0.7 * away);
            const double closed = 1.0 - opened;
            // Slit pinch towards the vertical seam.
            double x = seamX + (v.x() - seamX) * (0.015 + 0.985 * opened);
            // Unfurl: a travelling wave across the sheet, read as depth.
            const double across = (v.x() - seamX) / width;
            const double wave = std::sin(across * 9.0 + p * 11.0 + phase);
            x += closed * wave * width * 0.012;
            const double y = v.y() + closed * (wave * height * 0.018 + (v.y() - coreY) * -0.10);
            v.move(x, y);
        }
    }

    // Per-window uniforms; the offscreen pass that follows binds the same program.
    ShaderManager::instance()->pushShader(m_shader.get());
    m_shader->setUniform("progress", float(p));
    m_shader->setUniform("frameRect",
                         QVector4D((frame.x() - expanded.x()) / expanded.width(), (frame.y() - expanded.y()) / expanded.height(), frame.width() / expanded.width(), frame.height() / expanded.height()));
    m_shader->setUniform("frameSizePx", QVector2D(frame.width(), frame.height()));
    m_shader->setUniform("coreUv", QVector2D(summon.core.x() / width, summon.core.y() / height));
    m_shader->setUniform("whiteNits", float(m_whiteNits));
    m_shader->setUniform("seed", float(summon.seed % 1000) / 1000.0f);
    m_shader->setUniform("hasBurnMask", m_burnMask ? 1 : 0);
    m_shader->setUniform("burnMask", s_maskTextureUnit);
    ShaderManager::instance()->popShader();
    if (m_burnMask) {
        glActiveTexture(GL_TEXTURE0 + s_maskTextureUnit);
        m_burnMask->bind();
        glActiveTexture(GL_TEXTURE0);
    }
}

void ElementalSummonEffect::postPaintScreen()
{
    QList<EffectWindow *> done;
    for (auto it = m_summons.constBegin(); it != m_summons.constEnd(); ++it) {
        if (it->announced && progress(*it) >= 1.0) {
            done.append(it.key());
        } else {
            it.key()->addRepaintFull();
        }
    }
    for (EffectWindow *w : std::as_const(done)) {
        finish(w);
        w->addRepaintFull();
    }
    effects->postPaintScreen();
}

bool ElementalSummonEffect::ensureShader()
{
    if (m_shader) {
        return true;
    }
    if (m_shaderFailed || !effects->makeOpenGLContextCurrent()) {
        return false;
    }
    m_shader = ShaderManager::instance()->generateShaderFromFile(ShaderTrait::MapTexture | ShaderTrait::Modulate | ShaderTrait::AdjustSaturation | ShaderTrait::TransformColorspace,
                                                                 QString(),
                                                                 QStringLiteral(":/effects/elemental_summon/shaders/rift_burn.frag"));
    if (!m_shader) {
        qCWarning(ELEMENTAL_SUMMON) << "rift_burn.frag failed to compile; summons are disabled";
        m_shader.reset();
        m_shaderFailed = true;
        return false;
    }
    loadBurnMask();
    return true;
}

void ElementalSummonEffect::loadBurnMask()
{
    if (m_maskTried) {
        return;
    }
    m_maskTried = true;
    const QString relative = QStringLiteral("00_konsole_summon/rift_burn_mask.ktx2");
    QString path;
    if (const QString root = qEnvironmentVariable("ELEMENTAL_SPELLS_ASSETS"); !root.isEmpty()) {
        path = root + QLatin1Char('/') + relative;
    } else {
        path = QStandardPaths::locate(QStandardPaths::GenericDataLocation, QStringLiteral("elemental-spells/assets/") + relative);
    }
    QFile file(path);
    if (path.isEmpty() || !file.open(QIODevice::ReadOnly)) {
        qCWarning(ELEMENTAL_SUMMON) << "rift_burn_mask.ktx2 not found; using the procedural burn pattern";
        return;
    }
    if (!epoxy_has_gl_extension("GL_ARB_texture_compression_bptc") && !epoxy_has_gl_extension("GL_EXT_texture_compression_bptc") && epoxy_gl_version() < 42) {
        qCWarning(ELEMENTAL_SUMMON) << "no BPTC texture support; using the procedural burn pattern";
        return;
    }
    QString error;
    const auto mask = ElementalSpells::parseKtx2Bc7(file.readAll(), &error);
    if (!mask) {
        qCWarning(ELEMENTAL_SUMMON) << path << error;
        return;
    }
    const GLenum bc7 = 0x8E8C; // GL_COMPRESSED_RGBA_BPTC_UNORM
    m_burnMask = GLTexture::allocate(bc7, mask->size, mask->levels.size());
    if (!m_burnMask) {
        return;
    }
    m_burnMask->bind();
    for (int level = 0; level < mask->levels.size(); ++level) {
        const QByteArray &bytes = mask->levels.at(level);
        glCompressedTexSubImage2D(GL_TEXTURE_2D, level, 0, 0, std::max(mask->size.width() >> level, 1), std::max(mask->size.height() >> level, 1), bc7, bytes.size(), bytes.constData());
    }
    m_burnMask->unbind();
    m_burnMask->setFilter(GL_LINEAR_MIPMAP_LINEAR);
    m_burnMask->setWrapMode(GL_MIRRORED_REPEAT);
}

} // namespace KWin
