#include "ktx2.h"

#include <QtEndian>

#include <cstring>

namespace ElementalSpells
{

static const unsigned char s_magic[12] = {0xAB, 'K', 'T', 'X', ' ', '2', '0', 0xBB, '\r', '\n', 0x1A, '\n'};
static const quint32 s_vkFormatBc7Unorm = 145;

std::optional<Ktx2Bc7> parseKtx2Bc7(const QByteArray &file, QString *error)
{
    const auto fail = [error](const QString &what) -> std::optional<Ktx2Bc7> {
        if (error) {
            *error = what;
        }
        return std::nullopt;
    };
    const qsizetype headerSize = 80;
    if (file.size() < headerSize || std::memcmp(file.constData(), s_magic, sizeof(s_magic)) != 0) {
        return fail(QStringLiteral("not a KTX2 file"));
    }
    const auto u32 = [&file](qsizetype offset) {
        return qFromLittleEndian<quint32>(file.constData() + offset);
    };
    const auto u64 = [&file](qsizetype offset) {
        return qFromLittleEndian<quint64>(file.constData() + offset);
    };
    const quint32 format = u32(12);
    const quint32 width = u32(20);
    const quint32 height = u32(24);
    const quint32 depth = u32(28);
    const quint32 layers = u32(32);
    const quint32 faces = u32(36);
    const quint32 levelCount = qMax<quint32>(u32(40), 1);
    const quint32 supercompression = u32(44);
    if (format != s_vkFormatBc7Unorm) {
        return fail(QStringLiteral("vkFormat %1, expected BC7_UNORM (145)").arg(format));
    }
    if (supercompression != 0 || depth != 0 || layers > 1 || faces != 1) {
        return fail(QStringLiteral("only plain 2D, non-supercompressed files are supported"));
    }
    if (width == 0 || height == 0 || width > 16384 || height > 16384 || levelCount > 15) {
        return fail(QStringLiteral("implausible dimensions"));
    }
    if (file.size() < headerSize + qsizetype(levelCount) * 24) {
        return fail(QStringLiteral("truncated level index"));
    }
    Ktx2Bc7 out;
    out.size = QSize(width, height);
    for (quint32 level = 0; level < levelCount; ++level) {
        const qsizetype entry = headerSize + qsizetype(level) * 24;
        const quint64 offset = u64(entry);
        const quint64 length = u64(entry + 8);
        const quint64 w = qMax<quint32>(width >> level, 1);
        const quint64 h = qMax<quint32>(height >> level, 1);
        const quint64 expected = ((w + 3) / 4) * ((h + 3) / 4) * 16;
        if (length != expected || offset > quint64(file.size()) || length > quint64(file.size()) - offset) {
            return fail(QStringLiteral("level %1 has a bad size or offset").arg(level));
        }
        out.levels.append(file.mid(qsizetype(offset), qsizetype(length)));
    }
    return out;
}

} // namespace ElementalSpells
