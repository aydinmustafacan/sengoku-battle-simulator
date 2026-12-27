"""Block compression and KTX2 files, in plain numpy.

Desktop GPUs read these formats directly, so the game needs no transcoder and
the textures take a quarter of the memory of RGBA8.
"""
import struct

import numpy as np

BC3_SRGB = 138  # VK_FORMAT_BC3_SRGB_BLOCK
BC5_UNORM = 141  # VK_FORMAT_BC5_UNORM_BLOCK


def _blocks(img):
    """(h, w, c) to (blocks, 16, c); levels under 4 texels are padded."""
    h, w = img.shape[:2]
    img = np.pad(img, ((0, -h % 4), (0, -w % 4), (0, 0)), mode="edge")
    h, w, c = img.shape
    return img.reshape(h // 4, 4, w // 4, 4, c).swapaxes(1, 2).reshape(-1, 16, c)


def _pack_bits(idx, bits):
    """16 indices per block, first texel in the lowest bits."""
    out = np.zeros(len(idx), np.uint64)
    for k in range(16):
        out |= idx[:, k].astype(np.uint64) << np.uint64(bits * k)
    return out


def _single(v):
    """One channel (blocks, 16) in 0..255 to 8 bytes per block (BC4)."""
    hi = np.round(v.max(1)).astype(np.int64)
    lo = np.round(v.min(1)).astype(np.int64)
    flat = hi == lo
    # The first end must be the larger one to get eight steps.
    hi = np.where(flat & (hi < 255), hi + 1, hi)
    lo = np.where(flat & (hi == lo), lo - 1, lo)
    t = (hi[:, None] - v) / (hi - lo)[:, None] * 7
    step = np.clip(np.round(t), 0, 7).astype(np.int64)
    # Steps run hi..lo; the format numbers them 0, 2..7, 1.
    idx = np.array([0, 2, 3, 4, 5, 6, 7, 1])[step]
    word = hi.astype(np.uint64) | lo.astype(np.uint64) << np.uint64(8) | _pack_bits(idx, 3) << np.uint64(16)
    return word.astype("<u8").tobytes()


def _colour(rgb):
    """(blocks, 16, 3) in 0..255 to 8 bytes per block (BC1, four colours)."""
    mean = rgb.mean(1, keepdims=True)
    d = rgb - mean
    cov = np.einsum("bki,bkj->bij", d, d)
    axis = np.ones((len(rgb), 3))
    for _ in range(8):
        axis = np.einsum("bij,bj->bi", cov, axis) + 1e-6
        axis /= np.linalg.norm(axis, axis=1, keepdims=True)
    t = np.einsum("bki,bi->bk", d, axis)
    lo, hi = t.min(1), t.max(1)
    inset = (hi - lo) / 16
    ends = [mean[:, 0] + axis * (e)[:, None] for e in (hi - inset, lo + inset)]

    def to565(c):
        q = np.clip(np.round(c / 255 * [31, 63, 31]), 0, [31, 63, 31]).astype(np.int64)
        return q[:, 0] << 11 | q[:, 1] << 5 | q[:, 2]

    def from565(v):
        return np.stack([(v >> 11) / 31, (v >> 5 & 63) / 63, (v & 31) / 31], 1) * 255

    a, b = to565(ends[0]), to565(ends[1])
    a, b = np.maximum(a, b), np.minimum(a, b)
    ca, cb = from565(a), from565(b)
    palette = np.stack([ca, cb, (2 * ca + cb) / 3, (ca + 2 * cb) / 3], 1)
    idx = ((rgb[:, :, None] - palette[:, None]) ** 2).sum(3).argmin(2)
    idx[a == b] = 0
    word = a.astype(np.uint64) | b.astype(np.uint64) << np.uint64(16) | _pack_bits(idx, 2) << np.uint64(32)
    return word.astype("<u8").tobytes()


def _interleave(a, b):
    return np.stack([np.frombuffer(a, "<u8"), np.frombuffer(b, "<u8")], 1).tobytes()


def bc3(rgba):
    """(h, w, 4) in 0..255: colour plus an independent alpha channel."""
    b = _blocks(np.asarray(rgba, np.float64))
    return _interleave(_single(b[:, :, 3]), _colour(b[:, :, :3]))


def bc5(rg):
    """(h, w, 2) in 0..255: two independent channels, for normals."""
    b = _blocks(np.asarray(rg, np.float64))
    return _interleave(_single(b[:, :, 0]), _single(b[:, :, 1]))


def ktx2(path, fmt, size, levels, layers):
    """`levels`: the bytes of each mip, largest first, layers one after another."""
    srgb = fmt == BC3_SRGB
    # Data format descriptor: two 64-bit samples, alpha/red then colour/green.
    model = {BC3_SRGB: 130, BC5_UNORM: 132}[fmt]
    samples = {BC3_SRGB: (15, 0), BC5_UNORM: (0, 1)}[fmt]
    dfd = struct.pack("<IHHBBBBBBBBBBBBBBBB", 0, 2, 24 + 32, model, 1, 2 if srgb else 1, 0, 3, 3, 0, 0, 16, *[0] * 7)
    for k, channel in enumerate(samples):
        dfd += struct.pack("<HBBIII", k * 64, 63, channel, 0, 0, 0xFFFFFFFF)
    dfd = struct.pack("<I", len(dfd) + 4) + dfd
    dfd_at = 80 + 24 * len(levels)
    at = -(-(dfd_at + len(dfd)) // 16) * 16
    index, body = [None] * len(levels), b""
    for k in reversed(range(len(levels))):  # smallest first
        index[k] = struct.pack("<QQQ", at + len(body), len(levels[k]), len(levels[k]))
        body += levels[k]
    head = b"\xabKTX 20\xbb\r\n\x1a\n" + struct.pack("<9I", fmt, 1, size, size, 0, layers if layers > 1 else 0, 1, len(levels), 0)
    head += struct.pack("<4I2Q", dfd_at, len(dfd), 0, 0, 0, 0) + b"".join(index) + dfd
    with open(path, "wb") as f:
        f.write(head.ljust(at, b"\0") + body)
