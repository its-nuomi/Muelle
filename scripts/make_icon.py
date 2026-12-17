"""Builds Muelle's Windows hybrid .ico and web favicons from assets/brand/muelle-1024.png.

Writes assets/brand/muelle.ico, copies it to apps/settings/src-tauri/icons/icon.ico,
and updates Astro's public/brand raster icons. Run scripts/icon_preview.py afterwards
to refresh assets/brand/muelle-preview.png.

Usage: python scripts/make_icon.py
"""

import io
import shutil
import struct
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
BRAND = ROOT / "assets" / "brand"
MASTER = BRAND / "muelle-1024.png"
SETTINGS_ICON = ROOT / "apps" / "settings" / "src-tauri" / "icons" / "icon.ico"
ASTRO_PUBLIC = ROOT / "muelle" / "public"
ASTRO_BRAND = ROOT / "muelle" / "src" / "assets" / "brand"

ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
FAVICON_ICO_SIZES = (16, 32, 48)


def premultiply(image: Image.Image) -> Image.Image:
    rgba = np.asarray(image.convert("RGBA"), dtype=np.float32) / 255.0
    rgba[..., :3] *= rgba[..., 3:4]
    return Image.fromarray((np.clip(rgba, 0.0, 1.0) * 255.0 + 0.5).astype(np.uint8))


def shrink(master_premul: Image.Image, size: int) -> Image.Image:
    small = np.asarray(master_premul.resize((size, size), Image.LANCZOS), dtype=np.float32) / 255.0
    alpha = np.clip(small[..., 3:4], 0.0, 1.0)
    colour = np.where(alpha > 1e-4, small[..., :3] / np.maximum(alpha, 1e-4), 0.0)
    out = np.dstack([np.clip(colour, 0.0, 1.0), alpha])
    return Image.fromarray((out * 255.0 + 0.5).astype(np.uint8))


def encode_dib_frame(image: Image.Image) -> bytes:
    """Encodes an RGBA image as an uncompressed 32-bit BGRA ICO DIB + 1-bit AND mask.

    Microsoft's Windows icon guidelines recommend uncompressed 32-bit DIBs for
    all sizes below 256x256 so Explorer, Start Menu, and Windows Search
    (`SearchHost.exe`) always pick an exact native frame instead of rescaling.
    """
    rgba = np.asarray(image.convert("RGBA"), dtype=np.uint8)
    h, w, _ = rgba.shape
    flipped = rgba[::-1]
    bgra = np.empty_like(flipped)
    bgra[..., 0] = flipped[..., 2]
    bgra[..., 1] = flipped[..., 1]
    bgra[..., 2] = flipped[..., 0]
    bgra[..., 3] = flipped[..., 3]
    xor_bytes = bgra.tobytes()

    row_stride = ((w + 31) // 32) * 4
    and_mask = bytearray(row_stride * h)
    transparent = flipped[..., 3] == 0
    for y in range(h):
        row = transparent[y]
        base = y * row_stride
        for x in range(w):
            if row[x]:
                and_mask[base + (x >> 3)] |= 0x80 >> (x & 7)

    header = struct.pack(
        "<IIIHHIIIIII",
        40,
        w,
        h * 2,
        1,
        32,
        0,
        len(xor_bytes) + len(and_mask),
        0,
        0,
        0,
        0,
    )
    return header + xor_bytes + bytes(and_mask)


def encode_png_frame(image: Image.Image) -> bytes:
    buf = io.BytesIO()
    image.convert("RGBA").save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def write_ico(path: Path, frames: list[Image.Image]) -> None:
    """Writes a Windows-compliant hybrid .ico (DIB for <256px, PNG for 256px)."""
    payloads: list[tuple[int, int, bytes]] = []
    for frame in frames:
        w, h = frame.size
        data = encode_png_frame(frame) if w >= 256 or h >= 256 else encode_dib_frame(frame)
        payloads.append((w, h, data))

    count = len(payloads)
    offset = 6 + 16 * count
    entries = bytearray(struct.pack("<HHH", 0, 1, count))
    body = bytearray()
    for w, h, data in payloads:
        entries.extend(
            struct.pack(
                "<BBBBHHII",
                0 if w >= 256 else w,
                0 if h >= 256 else h,
                0,
                0,
                1,
                32,
                len(data),
                offset,
            )
        )
        body.extend(data)
        offset += len(data)

    raw = bytes(entries) + bytes(body)
    path.write_bytes(raw)

    _, ico_type, written = struct.unpack_from("<HHH", raw, 0)
    assert ico_type == 1 and written == len(frames), (
        f"Expected {len(frames)} icon frames, wrote {written}"
    )


def main() -> None:
    master = premultiply(Image.open(MASTER))
    frames = [shrink(master, size) for size in ICO_SIZES]
    write_ico(BRAND / "muelle.ico", frames)
    shutil.copyfile(BRAND / "muelle.ico", SETTINGS_ICON)

    shrink(master, 16).save(ASTRO_PUBLIC / "favicon-16x16.png", optimize=True)
    shrink(master, 32).save(ASTRO_PUBLIC / "favicon-32x32.png", optimize=True)
    shrink(master, 180).save(ASTRO_PUBLIC / "apple-touch-icon.png", optimize=True)
    shrink(master, 192).save(ASTRO_PUBLIC / "android-chrome-192x192.png", optimize=True)
    shrink(master, 512).save(ASTRO_PUBLIC / "android-chrome-512x512.png", optimize=True)
    shrink(master, 100).save(ASTRO_PUBLIC / "favicon.webp", format="WEBP", quality=95, method=6)
    write_ico(ASTRO_PUBLIC / "favicon.ico", [shrink(master, s) for s in FAVICON_ICO_SIZES])
    shrink(master, 512).save(ASTRO_BRAND / "muelle-app.webp", format="WEBP", quality=95, method=6)
    shrink(master, 100).save(ASTRO_BRAND / "muelle-icon.webp", format="WEBP", quality=95, method=6)
    print(f"wrote muelle.ico ({len(frames)} frames), Settings icon, and Astro icons from {MASTER.name}")


if __name__ == "__main__":
    main()
