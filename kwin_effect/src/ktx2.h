#pragma once

#include <QByteArray>
#include <QList>
#include <QSize>
#include <QString>

#include <optional>

namespace ElementalSpells
{

/** One BC7 KTX2 file: the only container the summon effect reads. */
struct Ktx2Bc7
{
    QSize size;
    /** Mip levels, largest first, as stored. */
    QList<QByteArray> levels;
};

/**
 * Parses an uncompressed-container (no supercompression), 2D, single-layer
 * VK_FORMAT_BC7_UNORM_BLOCK KTX2 file. Returns nothing, with @p error set,
 * for anything else.
 */
std::optional<Ktx2Bc7> parseKtx2Bc7(const QByteArray &file, QString *error);

} // namespace ElementalSpells
