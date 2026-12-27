"""Rasterize an egui look-test binary picture file as a PNG.

The file stores texture records followed by triangle records. A texture record
is byte 1, then little-endian u32 texture ID, width, and height, then RGBA8
pixels. A triangle record is byte 2, then texture ID, four f32 clip bounds,
u32 vertex and index counts, vertices, and u32 triangle indices. Each vertex
contains four f32 values (position x/y and UV x/y), followed by RGBA8 color.
"""

from __future__ import annotations

import argparse
import os
import struct
from pathlib import Path

import numpy as np
from PIL import Image

SCALE = 2


def read_u32(data: bytes, offset: int) -> tuple[int, int]:
    return struct.unpack_from("<I", data, offset)[0], offset + 4


def read_f32s(data: bytes, offset: int, count: int) -> tuple[tuple[float, ...], int]:
    return struct.unpack_from(f"<{count}f", data, offset), offset + 4 * count


def load_texture(data: bytes, offset: int) -> tuple[int, np.ndarray, int]:
    texture_id, width, height = struct.unpack_from("<III", data, offset)
    offset += 12
    length = width * height * 4
    pixels = np.frombuffer(data, np.uint8, length, offset).reshape(height, width, 4) / 255.0
    return texture_id, pixels, offset + length


def rasterize(data: bytes, width: int, height: int) -> Image.Image:
    """Draw the binary triangle stream onto an RGB image."""
    canvas = np.empty((height * SCALE, width * SCALE, 3), dtype=np.float64)
    canvas[:] = 0
    textures: dict[int, np.ndarray] = {}
    offset = 0
    while offset < len(data):
        record = data[offset]
        offset += 1
        if record == 1:
            texture_id, texture, offset = load_texture(data, offset)
            textures[texture_id] = texture
            continue
        if record != 2:
            raise ValueError(f"unknown record type {record} at byte {offset - 1}")

        texture_id, offset = read_u32(data, offset)
        clip, offset = read_f32s(data, offset, 4)
        vertex_count, offset = read_u32(data, offset)
        index_count, offset = read_u32(data, offset)
        vertices = np.frombuffer(
            data,
            dtype=np.dtype([("position_uv", "<f4", 4), ("color", "u1", 4)]),
            count=vertex_count,
            offset=offset,
        )
        offset += 20 * vertex_count
        triangles = np.frombuffer(data, "<u4", index_count, offset).reshape(-1, 3)
        offset += 4 * index_count
        points = vertices["position_uv"].astype(np.float64)
        colors = vertices["color"] / 255.0
        texture = textures[texture_id]
        tex_height, tex_width = texture.shape[:2]
        for triangle in triangles:
            corners = points[triangle]
            scaled = corners[:, :2] * SCALE
            x0 = max(int(np.floor(max(scaled[:, 0].min(), clip[0] * SCALE))), 0)
            x1 = min(int(np.ceil(min(scaled[:, 0].max(), clip[2] * SCALE))), width * SCALE)
            y0 = max(int(np.floor(max(scaled[:, 1].min(), clip[1] * SCALE))), 0)
            y1 = min(int(np.ceil(min(scaled[:, 1].max(), clip[3] * SCALE))), height * SCALE)
            if x1 <= x0 or y1 <= y0:
                continue
            denominator = (
                (scaled[1, 0] - scaled[0, 0]) * (scaled[2, 1] - scaled[0, 1])
                - (scaled[2, 0] - scaled[0, 0]) * (scaled[1, 1] - scaled[0, 1])
            )
            if abs(denominator) < 1e-9:
                continue
            grid_x, grid_y = np.meshgrid(np.arange(x0, x1) + 0.5, np.arange(y0, y1) + 0.5)
            weight_1 = (
                (grid_x - scaled[0, 0]) * (scaled[2, 1] - scaled[0, 1])
                - (scaled[2, 0] - scaled[0, 0]) * (grid_y - scaled[0, 1])
            ) / denominator
            weight_2 = (
                (scaled[1, 0] - scaled[0, 0]) * (grid_y - scaled[0, 1])
                - (grid_x - scaled[0, 0]) * (scaled[1, 1] - scaled[0, 1])
            ) / denominator
            weight_0 = 1 - weight_1 - weight_2
            mask = (weight_0 >= 0) & (weight_1 >= 0) & (weight_2 >= 0)
            if not mask.any():
                continue
            weights = np.stack((weight_0[mask], weight_1[mask], weight_2[mask]), axis=1)
            color = weights @ colors[triangle]
            uv = weights @ corners[:, 2:]
            sampled = texture[
                np.clip((uv[:, 1] * tex_height).astype(int), 0, tex_height - 1),
                np.clip((uv[:, 0] * tex_width).astype(int), 0, tex_width - 1),
            ]
            source = color * sampled
            region = canvas[y0:y1, x0:x1]
            region[mask] = source[:, :3] + region[mask] * (1 - source[:, 3:4])
    return Image.fromarray((np.clip(canvas, 0, 1) * 255).astype(np.uint8))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("picture", type=Path, help="input look-test binary file")
    parser.add_argument("--out", type=Path, help="PNG path (default: beside input)")
    parser.add_argument("--size", default=os.environ.get("LOOK_SIZE", "1280,760"), help="width,height")
    args = parser.parse_args()
    width, height = (int(value) for value in args.size.split(","))
    output = args.out or args.picture.with_suffix(".png")
    image = rasterize(args.picture.read_bytes(), width, height)
    image.save(output)
    print(output)


if __name__ == "__main__":
    main()
